use crate::{ClientError, DoToDoClient, HttpMethod, Transport};
use dotodo_protocol::{
    BatchRequest, BatchResponse, Item, ItemId, ItemKind, ListItemsQuery, ListItemsResponse,
    MoveTarget, NewItem, PatchItem, QuickCreateRequest, QuickCreateResponse, View,
};

fn view_str(view: View) -> &'static str {
    match view {
        View::Today => "today",
        View::Upcoming => "upcoming",
        View::Inbox => "inbox",
        View::All => "all",
        View::Done => "done",
        View::Trash => "trash",
    }
}

fn kind_str(kind: ItemKind) -> &'static str {
    match kind {
        ItemKind::Todo => "todo",
        ItemKind::Event => "event",
    }
}

impl<T: Transport> DoToDoClient<T> {
    pub async fn list_items(&self, query: &ListItemsQuery) -> Result<ListItemsResponse, ClientError> {
        let mut params: Vec<String> = Vec::new();
        if let Some(view) = query.view {
            params.push(format!("view={}", view_str(view)));
        }
        if let Some(kind) = query.kind {
            params.push(format!("kind={}", kind_str(kind)));
        }
        if let Some(from) = query.from {
            params.push(format!("from={from}"));
        }
        if let Some(to) = query.to {
            params.push(format!("to={to}"));
        }
        if let Some(days) = query.days {
            params.push(format!("days={days}"));
        }
        if let Some(q) = &query.q {
            params.push(format!("q={}", urlencoding::encode(q)));
        }
        for tag in &query.tag {
            params.push(format!("tag={}", urlencoding::encode(tag)));
        }
        if let Some(limit) = query.limit {
            params.push(format!("limit={limit}"));
        }
        if let Some(cursor) = &query.cursor {
            params.push(format!("cursor={}", urlencoding::encode(cursor)));
        }

        let path = if params.is_empty() {
            "/items".to_string()
        } else {
            format!("/items?{}", params.join("&"))
        };
        let http = self.build_request(HttpMethod::Get, &path);
        self.send_json::<(), _>(http, None).await
    }

    pub async fn create_item(
        &self,
        input: &NewItem,
        idempotency_key: Option<&str>,
    ) -> Result<Item, ClientError> {
        let mut http = self.build_request(HttpMethod::Post, "/items");
        if let Some(key) = idempotency_key {
            http = http.with_header("Idempotency-Key", key);
        }
        self.send_json(http, Some(input)).await
    }

    pub async fn quick_create(
        &self,
        text: impl Into<String>,
        dry_run: bool,
    ) -> Result<QuickCreateResponse, ClientError> {
        let path = if dry_run {
            "/items/quick?dry_run=true"
        } else {
            "/items/quick"
        };
        let http = self.build_request(HttpMethod::Post, path);
        let body = QuickCreateRequest { text: text.into() };
        self.send_json(http, Some(&body)).await
    }

    pub async fn get_item(&self, id: ItemId) -> Result<Item, ClientError> {
        let http = self.build_request(HttpMethod::Get, &format!("/items/{id}"));
        self.send_json::<(), _>(http, None).await
    }

    pub async fn patch_item(
        &self,
        id: ItemId,
        patch: &PatchItem,
        if_match_version: Option<u32>,
    ) -> Result<Item, ClientError> {
        let mut http = self.build_request(HttpMethod::Patch, &format!("/items/{id}"));
        if let Some(ver) = if_match_version {
            http = http.with_header("If-Match", format!("\"{ver}\""));
        }
        self.send_json(http, Some(patch)).await
    }

    pub async fn delete_item(
        &self,
        id: ItemId,
        if_match_version: Option<u32>,
    ) -> Result<(), ClientError> {
        let mut http = self.build_request(HttpMethod::Delete, &format!("/items/{id}"));
        if let Some(ver) = if_match_version {
            http = http.with_header("If-Match", format!("\"{ver}\""));
        }
        self.send_no_content::<()>(http, None).await
    }

    pub async fn complete_item(&self, id: ItemId) -> Result<Item, ClientError> {
        let http = self.build_request(HttpMethod::Post, &format!("/items/{id}/complete"));
        self.send_json::<(), _>(http, None).await
    }

    pub async fn reopen_item(&self, id: ItemId) -> Result<Item, ClientError> {
        let http = self.build_request(HttpMethod::Post, &format!("/items/{id}/reopen"));
        self.send_json::<(), _>(http, None).await
    }

    pub async fn restore_item(&self, id: ItemId) -> Result<Item, ClientError> {
        let http = self.build_request(HttpMethod::Post, &format!("/items/{id}/restore"));
        self.send_json::<(), _>(http, None).await
    }

    pub async fn move_item(&self, id: ItemId, target: &MoveTarget) -> Result<Item, ClientError> {
        let http = self.build_request(HttpMethod::Post, &format!("/items/{id}/move"));
        self.send_json(http, Some(target)).await
    }

    pub async fn batch_items(&self, req: &BatchRequest) -> Result<BatchResponse, ClientError> {
        let http = self.build_request(HttpMethod::Post, "/items/batch");
        self.send_json(http, Some(req)).await
    }
}
