use egui::{ColorImage, TextureHandle, TextureOptions};
use reqwest::Client;
use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;
use tokio::runtime::Runtime;

enum TexEntry {
    Loading,
    Ready(TextureHandle),
    Failed,
}

struct LoadedImage {
    url: String,
    image: Option<ColorImage>,
}

pub struct TextureCache {
    entries: HashMap<String, TexEntry>,
    tx: Sender<LoadedImage>,
    rx: Receiver<LoadedImage>,
    http: Client,
    runtime: Arc<Runtime>,
}

impl TextureCache {
    pub fn new(runtime: Arc<Runtime>) -> Self {
        let (tx, rx) = mpsc::channel();
        let http = Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .unwrap_or_else(|_| Client::new());

        Self {
            entries: HashMap::new(),
            tx,
            rx,
            http,
            runtime,
        }
    }

    pub fn poll_uploads(&mut self, ctx: &egui::Context) {
        while let Ok(item) = self.rx.try_recv() {
            match item.image {
                Some(img) => {
                    let handle = ctx.load_texture(item.url.clone(), img, TextureOptions::LINEAR);
                    self.entries.insert(item.url, TexEntry::Ready(handle));
                }
                None => {
                    self.entries.insert(item.url, TexEntry::Failed);
                }
            }
        }
    }

    pub fn get_or_fetch(&mut self, ctx: &egui::Context, url: &str) -> Option<&TextureHandle> {
        if url.is_empty() {
            return None;
        }
        if !self.entries.contains_key(url) {
            self.entries.insert(url.to_string(), TexEntry::Loading);
            let url_owned = url.to_string();
            let http = self.http.clone();
            let tx = self.tx.clone();
            let ctx_clone = ctx.clone();

            self.runtime.spawn(async move {
                let decoded = fetch_and_decode(&http, &url_owned).await;
                let _ = tx.send(LoadedImage {
                    url: url_owned,
                    image: decoded,
                });
                ctx_clone.request_repaint();
            });
        }

        match self.entries.get(url) {
            Some(TexEntry::Ready(handle)) => Some(handle),
            _ => None,
        }
    }
}

async fn fetch_and_decode(client: &Client, url: &str) -> Option<ColorImage> {
    let bytes = client.get(url).send().await.ok()?.bytes().await.ok()?;
    let dyn_img = image::load_from_memory(&bytes).ok()?;
    let rgba = dyn_img.into_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Some(ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
}
