//! How a search on Modrinth is narrowed down and sorted.

use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sort {
    Downloads,
    Follows,
    Newest,
    Updated,
}

impl Sort {
    /// What Modrinth calls it.
    pub(crate) fn index(self) -> &'static str {
        match self {
            Sort::Downloads => "downloads",
            Sort::Follows => "follows",
            Sort::Newest => "newest",
            Sort::Updated => "updated",
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Filter {
    /// Modrinth's names of categories. A result has one of every list.
    pub categories: Vec<Vec<String>>,
    /// Without it, the best matches come first.
    pub sort: Option<Sort>,
    /// A project that every result needs, so that only its add-ons are found.
    pub addon_to: Option<String>,
}

impl Filter {
    pub(crate) fn facets(&self) -> impl Iterator<Item = Vec<String>> {
        let lists = self.categories.iter().filter(|list| !list.is_empty());
        let needs = self.addon_to.iter();
        lists
            .map(|list| list.iter().map(|c| format!("categories:{c}")).collect())
            .chain(needs.map(|id| vec![format!("required_dependency_project_ids:{id}")]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn narrows_down_to_categories_and_add_ons() {
        let filter = Filter {
            categories: vec![vec!["magic".into(), "food".into()], vec![]],
            addon_to: Some("abc".into()),
            ..Filter::default()
        };
        let facets: Vec<_> = filter.facets().collect();
        assert_eq!(
            facets,
            [
                vec!["categories:magic", "categories:food"],
                vec!["required_dependency_project_ids:abc"],
            ]
        );
    }
}
