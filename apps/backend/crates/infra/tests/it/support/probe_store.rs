//! 試験用の `ObjectStore`。`InMemory` を包み、GET したキーを数え、指定したキーの GET を失敗させる。

use std::{
    collections::BTreeSet,
    fmt,
    sync::{Arc, Mutex},
};

use async_trait::async_trait;
use futures_util::stream::BoxStream;
use object_store::{
    CopyOptions, GetOptions, GetResult, ListResult, MultipartUpload, ObjectMeta, ObjectStore,
    PutMultipartOptions, PutOptions, PutPayload, PutResult, RenameOptions, Result,
    memory::InMemory, path::Path,
};

#[derive(Debug, Default)]
struct State {
    gets: Vec<String>,
    failing: BTreeSet<String>,
}

/// `InMemory` に委ねる。`get_opts`（本体を読む呼び出し。HEAD は数えない）を、読んだキーの順に記録する。
#[derive(Debug, Clone, Default)]
pub struct ProbeStore {
    inner: Arc<InMemory>,
    state: Arc<Mutex<State>>,
}

impl ProbeStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// これまでに GET したキー（呼んだ順）。
    pub fn gets(&self) -> Vec<String> {
        self.state.lock().unwrap().gets.clone()
    }

    /// GET の記録を空にする（次の照会の GET だけを数えるため）。
    pub fn reset_gets(&self) {
        self.state.lock().unwrap().gets.clear();
    }

    /// `key` の GET を失敗させる。
    pub fn fail_get(&self, key: &str) {
        self.state.lock().unwrap().failing.insert(key.to_string());
    }

    /// 失敗させるのをやめる。
    pub fn stop_failing(&self) {
        self.state.lock().unwrap().failing.clear();
    }
}

impl fmt::Display for ProbeStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ProbeStore({})", self.inner)
    }
}

#[async_trait]
impl ObjectStore for ProbeStore {
    async fn put_opts(
        &self,
        location: &Path,
        payload: PutPayload,
        opts: PutOptions,
    ) -> Result<PutResult> {
        self.inner.put_opts(location, payload, opts).await
    }

    async fn put_multipart_opts(
        &self,
        location: &Path,
        opts: PutMultipartOptions,
    ) -> Result<Box<dyn MultipartUpload>> {
        self.inner.put_multipart_opts(location, opts).await
    }

    async fn get_opts(&self, location: &Path, options: GetOptions) -> Result<GetResult> {
        if !options.head {
            let mut state = self.state.lock().unwrap();
            state.gets.push(location.to_string());
            if state.failing.contains(location.as_ref()) {
                return Err(object_store::Error::Generic {
                    store: "ProbeStore",
                    source: format!("{location} を読めない（試験が起こした失敗）").into(),
                });
            }
        }
        self.inner.get_opts(location, options).await
    }

    fn delete_stream(
        &self,
        locations: BoxStream<'static, Result<Path>>,
    ) -> BoxStream<'static, Result<Path>> {
        self.inner.delete_stream(locations)
    }

    fn list(&self, prefix: Option<&Path>) -> BoxStream<'static, Result<ObjectMeta>> {
        self.inner.list(prefix)
    }

    async fn list_with_delimiter(&self, prefix: Option<&Path>) -> Result<ListResult> {
        self.inner.list_with_delimiter(prefix).await
    }

    async fn copy_opts(&self, from: &Path, to: &Path, options: CopyOptions) -> Result<()> {
        self.inner.copy_opts(from, to, options).await
    }

    async fn rename_opts(&self, from: &Path, to: &Path, options: RenameOptions) -> Result<()> {
        self.inner.rename_opts(from, to, options).await
    }
}
