use dotodo_protocol::ItemId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WebRoute {
    List,
    All,
    Done,
    Trash,
    NewItem,
    EditItem(ItemId),
    Settings,
}

/// Parse browser `location.pathname` into a typed route (supports Bark deep links `/item/:id`).
pub fn parse_route_path(pathname: &str) -> WebRoute {
    let trimmed = pathname.trim_matches('/');
    if trimmed.is_empty() {
        return WebRoute::List;
    }
    if trimmed == "all" {
        return WebRoute::All;
    }
    if trimmed == "done" {
        return WebRoute::Done;
    }
    if trimmed == "trash" {
        return WebRoute::Trash;
    }
    if trimmed == "new" {
        return WebRoute::NewItem;
    }
    if trimmed == "settings" {
        return WebRoute::Settings;
    }
    if let Some(raw_id) = trimmed.strip_prefix("item/")
        && let Ok(id) = raw_id.trim_matches('/').parse::<ItemId>()
    {
        return WebRoute::EditItem(id);
    }
    WebRoute::List
}

pub fn route_to_path(route: &WebRoute) -> String {
    match route {
        WebRoute::List => "/".to_string(),
        WebRoute::All => "/all".to_string(),
        WebRoute::Done => "/done".to_string(),
        WebRoute::Trash => "/trash".to_string(),
        WebRoute::NewItem => "/new".to_string(),
        WebRoute::EditItem(id) => format!("/item/{id}"),
        WebRoute::Settings => "/settings".to_string(),
    }
}

pub fn current_route() -> WebRoute {
    let pathname = web_sys::window()
        .and_then(|w| w.location().pathname().ok())
        .unwrap_or_default();
    parse_route_path(&pathname)
}

pub fn sync_browser_url(route: &WebRoute) {
    let target = route_to_path(route);
    if let Some(win) = web_sys::window()
        && let Ok(history) = win.history()
    {
        let current = win.location().pathname().unwrap_or_default();
        if current != target {
            let _ = history.replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(&target));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_deep_link_and_standard_routes() {
        let id = ItemId::new();
        let path = format!("/item/{id}");
        assert_eq!(parse_route_path(&path), WebRoute::EditItem(id));
        assert_eq!(route_to_path(&WebRoute::EditItem(id)), path);

        assert_eq!(parse_route_path("/"), WebRoute::List);
        assert_eq!(parse_route_path("/all"), WebRoute::All);
        assert_eq!(route_to_path(&WebRoute::All), "/all");
        assert_eq!(parse_route_path("/done"), WebRoute::Done);
        assert_eq!(route_to_path(&WebRoute::Done), "/done");
        assert_eq!(parse_route_path("/trash"), WebRoute::Trash);
        assert_eq!(route_to_path(&WebRoute::Trash), "/trash");
        assert_eq!(parse_route_path("/new"), WebRoute::NewItem);
        assert_eq!(parse_route_path("/settings"), WebRoute::Settings);
        assert_eq!(parse_route_path("/item/not-a-uuid"), WebRoute::List);
        assert_eq!(parse_route_path("/unknown/path"), WebRoute::List);
    }
}
