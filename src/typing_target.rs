//! Where text goes when a request names no field.
//!
//! A browser puts the caret in its address bar when a page opens, but words to
//! type are meant for the page. The accessibility tree alone does not say which
//! field is which, so every agent had to work it out from names that change
//! with the interface language.

use std::collections::HashSet;

use schemars::JsonSchema;
use serde::Serialize;

use crate::atspi_tree::AccessibilityNode;

/// The window's text fields, by element_index.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub(crate) struct TypingFields {
    /// The field that takes text no request placed: the focused field, or the
    /// page's only field when the caret is in the address bar or nowhere.
    /// Absent when several page fields could be meant; choose from page_fields.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub focused: Option<u32>,
    /// A browser's address bar. Type only web addresses and searches there.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address_bar: Option<u32>,
    /// Editable fields inside a web page.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub page_fields: Vec<u32>,
}

const BROWSERS: &[&str] = &[
    "chrome",
    "chromium",
    "firefox",
    "brave",
    "edge",
    "opera",
    "vivaldi",
    "librewolf",
    "epiphany",
    "zen browser",
];

fn has_state(node: &AccessibilityNode, state: &str) -> bool {
    node.states.iter().any(|held| held == state)
}

/// `None` when no field takes text. `nodes` list parents before children, as
/// the traversal reads them.
pub(crate) fn typing_fields(nodes: &[AccessibilityNode]) -> Option<TypingFields> {
    let mut inside = HashSet::new();
    for node in nodes {
        if node.role == "document web" || node.parent_index.is_some_and(|up| inside.contains(&up)) {
            inside.insert(node.index);
        }
    }
    let fields: Vec<&AccessibilityNode> = nodes
        .iter()
        .filter(|node| {
            has_state(node, "editable")
                && has_state(node, "showing")
                && node.role != "document web"
                // An editable block inside an editor is part of that editor.
                && !node.parent_index.is_some_and(|up| {
                    nodes.iter().any(|parent| parent.index == up && has_state(parent, "editable"))
                })
        })
        .collect();
    if fields.is_empty() {
        return None;
    }
    let browser = nodes
        .iter()
        .filter(|node| matches!(node.role.as_str(), "application" | "frame"))
        .filter_map(|node| node.name.as_deref())
        .any(|name| {
            let name = name.to_lowercase();
            BROWSERS.iter().any(|browser| name.contains(browser))
        });
    // The highest field outside the page. Find bars sit lower.
    let address_bar = fields
        .iter()
        .filter(|node| browser && !inside.is_empty() && !inside.contains(&node.index))
        .min_by_key(|node| node.bounds.as_ref().map_or(i32::MAX, |bounds| bounds.y))
        .map(|node| node.index);
    let page_fields: Vec<u32> = fields
        .iter()
        .map(|node| node.index)
        .filter(|index| inside.contains(index))
        .collect();
    let focused = fields
        .iter()
        .find(|node| has_state(node, "focused"))
        .map(|node| node.index);
    let in_page = address_bar.is_some()
        && !page_fields.is_empty()
        && (focused.is_none() || focused == address_bar);
    let target = match (in_page, page_fields.as_slice(), fields.as_slice()) {
        (true, [only], _) => Some(*only),
        (true, _, _) => None,
        (false, _, [only]) => focused.or(Some(only.index)),
        (false, _, _) => focused,
    };
    Some(TypingFields {
        target,
        focused,
        address_bar,
        page_fields,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::atspi_tree::Bounds;

    fn node(
        index: u32,
        parent: Option<u32>,
        role: &str,
        y: i32,
        states: &[&str],
    ) -> AccessibilityNode {
        AccessibilityNode {
            index,
            parent_index: parent,
            depth: 0,
            object_ref: format!(":1.1/{index}"),
            role: role.to_string(),
            name: (role == "application").then(|| "Google Chrome".to_string()),
            description: None,
            child_count: 0,
            bounds: Some(Bounds {
                x: 0,
                y,
                width: 300,
                height: 30,
            }),
            states: states.iter().map(|state| state.to_string()).collect(),
            actions: Vec::new(),
            value: None,
            text: None,
            supports_editable_text: false,
        }
    }

    const FIELD: &[&str] = &["editable", "showing"];
    const IN_USE: &[&str] = &["editable", "showing", "focused"];

    fn browser(bar: &[&str], fields: &[&[&str]]) -> Vec<AccessibilityNode> {
        let mut nodes = vec![
            node(0, None, "application", 0, &[]),
            node(1, Some(0), "document web", 90, &["focused"]),
            node(2, Some(0), "entry", 60, bar),
            node(3, Some(1), "section", 100, &[]),
        ];
        for (at, states) in fields.iter().enumerate() {
            nodes.push(node(
                4 + at as u32,
                Some(3),
                "entry",
                200 + 50 * at as i32,
                states,
            ));
        }
        nodes
    }

    #[test]
    fn the_only_page_field_wins_over_the_address_bar() {
        for bar in [FIELD, IN_USE] {
            let found = typing_fields(&browser(bar, &[FIELD])).unwrap();
            assert_eq!((found.target, found.address_bar), (Some(4), Some(2)));
        }
    }

    #[test]
    fn several_page_fields_leave_the_choice_open() {
        let found = typing_fields(&browser(IN_USE, &[FIELD, FIELD])).unwrap();
        assert_eq!(found.target, None);
        assert_eq!(found.page_fields, [4, 5]);
    }

    #[test]
    fn a_field_in_use_keeps_the_text() {
        let found = typing_fields(&browser(FIELD, &[FIELD, IN_USE])).unwrap();
        assert_eq!(found.target, Some(5));
        // A find bar is outside the page too, below the address bar.
        let mut nodes = browser(FIELD, &[FIELD]);
        nodes.push(node(9, Some(0), "entry", 95, IN_USE));
        let found = typing_fields(&nodes).unwrap();
        assert_eq!((found.target, found.address_bar), (Some(9), Some(2)));
    }

    #[test]
    fn other_apps_have_no_address_bar() {
        // A mail window: the recipient field is above an editable message.
        let mut nodes = browser(IN_USE, &[FIELD]);
        nodes[0].name = Some("Thunderbird".to_string());
        let found = typing_fields(&nodes).unwrap();
        assert_eq!((found.target, found.address_bar), (Some(2), None));
        assert_eq!(typing_fields(&nodes[..2]), None);
    }
}
