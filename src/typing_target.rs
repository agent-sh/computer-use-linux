//! Where text goes when a request names no field.
//!
//! A browser puts the caret in its address bar when a page opens, but words to
//! type are meant for the page. The accessibility tree alone does not say which
//! field is which, so every agent had to work it out from names that change
//! with the interface language.

use std::collections::HashMap;

use schemars::JsonSchema;
use serde::Serialize;

use crate::atspi_tree::AccessibilityNode;

/// The window's text fields, by element_index.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub(crate) struct TypingFields {
    /// Where text belongs when the request names no field: the focused field,
    /// or the only field when none is focused or the caret is in the address
    /// bar. Focus it first unless it equals `focused`. Never the address bar,
    /// nor a password field that is not focused. Absent when several fields
    /// could be meant or the tree was truncated; choose from page_fields.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<u32>,
    /// The field with the caret. Absent when focus is elsewhere, such as on a button.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub focused: Option<u32>,
    /// A browser's address bar. Type only web addresses and searches there.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address_bar: Option<u32>,
    /// Editable fields inside the web page, also those scrolled out of view.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub page_fields: Vec<u32>,
}

/// Whole words of the application's own name. Window titles carry page and
/// document names, so they say nothing.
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
    "zen",
];

struct Field {
    index: u32,
    in_page: bool,
    focused: bool,
    password: bool,
    top: i32,
}

/// What a node passes on to its children.
#[derive(Clone, Copy, Default)]
struct Inside {
    /// In a web page, and whether that page is on screen: Firefox lists the
    /// pages of hidden tabs too.
    page: Option<bool>,
    /// In an editable node. The blocks of an editor are part of that editor.
    editor: bool,
}

/// `None` when no field takes text. `nodes` list parents before children, as
/// the traversal reads them. `truncated` says that some were not read.
pub(crate) fn typing_fields(nodes: &[AccessibilityNode], truncated: bool) -> Option<TypingFields> {
    let mut inside: HashMap<u32, Inside> = HashMap::with_capacity(nodes.len());
    let mut fields = Vec::new();
    for node in nodes {
        let has = |state: &str| node.states.iter().any(|held| held == state);
        let up = node
            .parent_index
            .and_then(|parent| inside.get(&parent).copied())
            .unwrap_or_default();
        // WebKitGTK leaves the role name empty, so its roles read as AT-SPI enum names.
        let page = if matches!(node.role.as_str(), "document web" | "DocumentWeb") {
            Some(has("showing") && up.page != Some(false))
        } else {
            up.page
        };
        let editable = has("editable");
        inside.insert(
            node.index,
            Inside {
                page,
                editor: up.editor || editable,
            },
        );
        if editable
            && !up.editor
            && (has("sensitive") || has("enabled"))
            && page.unwrap_or_else(|| has("showing"))
        {
            fields.push(Field {
                index: node.index,
                in_page: page.is_some(),
                focused: has("focused"),
                password: matches!(node.role.as_str(), "password text" | "PasswordText"),
                top: node.bounds.as_ref().map_or(i32::MAX, |bounds| bounds.y),
            });
        }
    }
    if fields.is_empty() {
        return None;
    }
    let browser = nodes
        .iter()
        .filter(|node| matches!(node.role.as_str(), "application" | "Application"))
        .filter_map(|node| node.name.as_deref())
        .any(|name| {
            name.to_lowercase()
                .split(|letter: char| !letter.is_alphanumeric())
                .any(|word| BROWSERS.contains(&word))
        });
    // The highest field outside the page. Find bars sit lower.
    let address_bar = fields
        .iter()
        .filter(|field| browser && !field.in_page && inside.values().any(|at| at.page.is_some()))
        .min_by_key(|field| field.top)
        .map(|field| field.index);
    let focused = fields
        .iter()
        .find(|field| field.focused)
        .map(|field| field.index);
    let target = focused.filter(|_| focused != address_bar).or_else(|| {
        let mut open = fields
            .iter()
            .filter(|field| address_bar.is_none() || field.in_page);
        match (open.next(), open.next()) {
            (Some(only), None) if !truncated && !only.password => Some(only.index),
            _ => None,
        }
    });
    Some(TypingFields {
        target,
        focused,
        address_bar,
        page_fields: fields
            .iter()
            .filter(|field| field.in_page)
            .map(|field| field.index)
            .collect(),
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
        states: &str,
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
            states: states.split_whitespace().map(str::to_string).collect(),
            actions: Vec::new(),
            value: None,
            text: None,
            supports_editable_text: false,
        }
    }

    const FIELD: &str = "editable sensitive showing";
    const IN_USE: &str = "editable sensitive showing focused";
    const BELOW: &str = "editable sensitive";

    /// Application 0, page 1, address bar 2, a section 3, then the page's fields from 4.
    fn browser(bar: &str, fields: &[&str]) -> Vec<AccessibilityNode> {
        let mut nodes = vec![
            node(0, None, "application", 0, ""),
            node(1, Some(0), "document web", 90, "showing focused"),
            node(2, Some(0), "entry", 60, bar),
            node(3, Some(1), "section", 100, "showing"),
        ];
        for (at, states) in fields.iter().enumerate() {
            let at = at as u32;
            nodes.push(node(4 + at, Some(3), "entry", 200 + 50 * at as i32, states));
        }
        nodes
    }

    fn found(nodes: &[AccessibilityNode]) -> TypingFields {
        typing_fields(nodes, false).unwrap()
    }

    #[test]
    fn the_only_page_field_wins_over_the_address_bar() {
        for bar in [FIELD, IN_USE] {
            let got = found(&browser(bar, &[FIELD]));
            assert_eq!((got.target, got.address_bar), (Some(4), Some(2)));
        }
    }

    #[test]
    fn the_address_bar_is_never_the_target() {
        for bar in [FIELD, IN_USE] {
            let got = found(&browser(bar, &[]));
            assert_eq!((got.target, got.address_bar), (None, Some(2)));
        }
    }

    #[test]
    fn several_or_unread_fields_leave_the_choice_open() {
        for fields in [[FIELD, FIELD], [FIELD, BELOW]] {
            let got = found(&browser(IN_USE, &fields));
            assert_eq!(got.target, None);
            assert_eq!(got.page_fields, [4, 5]);
        }
        let nodes = browser(IN_USE, &[FIELD]);
        assert_eq!(typing_fields(&nodes, true).unwrap().target, None);
        let nodes = browser(FIELD, &[IN_USE]);
        assert_eq!(typing_fields(&nodes, true).unwrap().target, Some(4));
    }

    #[test]
    fn a_field_in_use_keeps_the_text() {
        assert_eq!(found(&browser(FIELD, &[FIELD, IN_USE])).target, Some(5));
        // A find bar is outside the page too, below the address bar.
        let mut nodes = browser(FIELD, &[FIELD]);
        nodes.push(node(9, Some(0), "entry", 95, IN_USE));
        let got = found(&nodes);
        assert_eq!((got.target, got.address_bar), (Some(9), Some(2)));
    }

    #[test]
    fn disabled_fields_and_hidden_tabs_do_not_count() {
        let got = found(&browser(IN_USE, &["editable showing", FIELD]));
        assert_eq!((got.target, got.page_fields), (Some(5), vec![5]));
        let mut nodes = browser(IN_USE, &[FIELD]);
        nodes.push(node(7, Some(0), "document web", 90, ""));
        nodes.push(node(8, Some(7), "entry", 200, BELOW));
        assert_eq!(found(&nodes).page_fields, [4]);
    }

    #[test]
    fn an_unfocused_password_field_is_not_a_target() {
        let mut nodes = browser(IN_USE, &[FIELD]);
        nodes[4].role = "password text".to_string();
        let got = found(&nodes);
        assert_eq!((got.target, got.page_fields), (None, vec![4]));
    }

    #[test]
    fn an_editor_is_one_field() {
        // Firefox: the frame's document is the editor, and a list in it is read-only.
        let mut nodes = browser(FIELD, &[FIELD]);
        nodes.push(node(5, Some(3), "document web", 300, IN_USE));
        nodes.push(node(6, Some(5), "list", 310, "showing read-only"));
        nodes.push(node(7, Some(6), "list item", 310, FIELD));
        let got = found(&nodes);
        assert_eq!((got.target, got.page_fields), (Some(5), vec![4, 5]));
    }

    #[test]
    fn webkit_role_names_are_pages_too() {
        let mut nodes = browser(IN_USE, &[FIELD]);
        nodes[0].name = Some("Epiphany".to_string());
        nodes[1].role = "DocumentWeb".to_string();
        assert_eq!(found(&nodes).target, Some(4));
    }

    #[test]
    fn other_apps_have_no_address_bar() {
        // A mail window: the recipient field is above an editable message.
        let mut nodes = browser(IN_USE, &[FIELD]);
        nodes[0].name = Some("Thunderbird".to_string());
        nodes.push(node(9, None, "frame", 0, "showing"));
        nodes[5].name = Some("Write: Edge cases in Chrome - Thunderbird".to_string());
        let got = found(&nodes);
        assert_eq!((got.target, got.address_bar), (Some(2), None));
        assert_eq!(typing_fields(&nodes[..2], false), None);
    }
}
