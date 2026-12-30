//! 原生入口与受信描述的纯数据合并。真实启动对象、节点身份和授权由宿主保管。
use super::{Catalog, Recipe, valid};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

/// 来源必须能区分安装渠道、用户空间等可能发生入口 ID 冲突的范围。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Origin {
    Native(String),
    Recipe,
}

/// 展示名称、图标和列表位置不参与身份判断。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct EntryKey {
    pub node: String,
    pub origin: Origin,
    pub id: String,
}

/// 由宿主独立验证对应关系后提供。摘要绑定精确内容，本身不表示可信。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecipeLink {
    pub id: String,
    pub source_digest: String,
}

impl From<&Recipe> for RecipeLink {
    fn from(recipe: &Recipe) -> Self {
        Self {
            id: recipe.id.clone(),
            source_digest: recipe.source_digest.clone(),
        }
    }
}

/// 单个节点上发现的入口。能力是宿主实际提供的标识，不是对助手的授权。
#[derive(Debug, Clone)]
pub struct NativeEntry {
    pub source: String,
    pub id: String,
    pub name: String,
    pub icon: Option<String>,
    pub capabilities: BTreeSet<String>,
    pub recipe: Option<RecipeLink>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Association {
    None,
    MissingOrInvalid,
    Conflict,
    Matched(RecipeLink),
}

#[derive(Debug)]
pub struct AppEntry {
    pub name: String,
    pub icon: Option<String>,
    pub capabilities: BTreeSet<String>,
    pub association: Association,
    generation: Arc<()>,
}

impl AppEntry {
    /// 仅从该节点当前受信目录按 ID 和摘要再取一次。禁止用本机目录替代离线节点。
    pub fn recipe<'a>(&self, catalog: &'a Catalog) -> Option<&'a Recipe> {
        let Association::Matched(link) = &self.association else {
            return None;
        };
        catalog
            .recipe(&link.id)
            .filter(|r| r.source_digest == link.source_digest)
    }
}

/// 一次菜单选择，只能在原目录的同一节点快照中解析。不可作为远程凭据。
#[derive(Debug, Clone)]
pub struct Selection {
    key: EntryKey,
    generation: Arc<()>,
}

impl Selection {
    pub fn key(&self) -> &EntryKey {
        &self.key
    }
}

#[derive(Default, Debug)]
pub struct AppDirectory {
    entries: BTreeMap<EntryKey, AppEntry>,
}

impl AppDirectory {
    /// 以该节点完整快照替换旧数据。standalone 是宿主另行开放的 Recipe 启动项 ID
    /// （含虚拟应用）。无关联时不会根据名称或 match 创建关系或补回已卸载应用。
    pub fn replace_node<'a>(
        &mut self,
        node: &str,
        catalog: &Catalog,
        entries: impl IntoIterator<Item = NativeEntry>,
        standalone: impl IntoIterator<Item = &'a str>,
    ) -> Result<(), String> {
        self.disconnect(node);
        if !valid(node) {
            return Err("节点身份无效".into());
        }
        let generation = Arc::new(());
        let index = catalog.unique_index();
        let mut next = BTreeMap::<EntryKey, AppEntry>::new();
        for entry in entries {
            if !valid(&entry.source)
                || !valid(&entry.id)
                || !valid(&entry.name)
                || !entry.capabilities.iter().all(|c| valid(c))
            {
                return Err("原生入口无效".into());
            }
            let key = EntryKey {
                node: node.into(),
                origin: Origin::Native(entry.source),
                id: entry.id,
            };
            let association = match entry.recipe {
                None => Association::None,
                Some(link)
                    if index.get(link.id.as_str()).is_some_and(|r| {
                        r.source_digest == link.source_digest
                            && matches!(r.kind.as_str(), "gui" | "tui" | "cli")
                    }) =>
                {
                    Association::Matched(link)
                }
                Some(_) => Association::MissingOrInvalid,
            };
            if let Some(existing) = next.get_mut(&key) {
                // 元数据以最后一次为准，能力只取交集。缺失或矛盾的关联不能恢复增强。
                existing.name = entry.name;
                existing.icon = entry.icon;
                existing
                    .capabilities
                    .retain(|c| entry.capabilities.contains(c));
                if existing.association != association {
                    existing.association = Association::Conflict;
                }
            } else {
                next.insert(
                    key,
                    AppEntry {
                        name: entry.name,
                        icon: entry.icon,
                        capabilities: entry.capabilities,
                        association,
                        generation: generation.clone(),
                    },
                );
            }
        }
        let enhanced: BTreeSet<_> = next
            .values()
            .filter_map(|entry| match &entry.association {
                Association::Matched(link) => Some(link.id.clone()),
                _ => None,
            })
            .collect();
        for id in standalone {
            if enhanced.contains(id) {
                continue;
            }
            let Some(&recipe) = index.get(id) else {
                continue;
            };
            let Some(launch) = &recipe.launch else {
                continue;
            };
            let key = EntryKey {
                node: node.into(),
                origin: Origin::Recipe,
                id: id.into(),
            };
            next.insert(
                key,
                AppEntry {
                    name: launch.title.clone(),
                    icon: None,
                    capabilities: BTreeSet::new(),
                    association: Association::Matched(recipe.into()),
                    generation: generation.clone(),
                },
            );
        }
        self.entries.append(&mut next);
        Ok(())
    }

    pub fn disconnect(&mut self, node: &str) {
        self.entries.retain(|key, _| key.node != node);
    }

    pub fn entries(&self) -> impl Iterator<Item = (&EntryKey, &AppEntry)> {
        self.entries.iter()
    }

    /// 在展示时保存选择，不能在执行时用旧下标重新选择。
    pub fn select(&self, key: &EntryKey) -> Option<Selection> {
        let entry = self.entries.get(key)?;
        Some(Selection {
            key: key.clone(),
            generation: entry.generation.clone(),
        })
    }

    pub fn resolve(&self, selection: &Selection) -> Option<&AppEntry> {
        self.entries
            .get(&selection.key)
            .filter(|entry| Arc::ptr_eq(&selection.generation, &entry.generation))
    }
}
