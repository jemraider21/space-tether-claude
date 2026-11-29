//! File-watch subscription: fires when a config key or `usage.json` changes.

use std::path::PathBuf;

use cosmic::iced::Subscription;
use cosmic::iced::futures::{SinkExt, StreamExt, channel::mpsc};
use cosmic::iced::stream::channel;
use notify::{RecursiveMode, Watcher};

/// Emits `()` whenever a file in `config_dir` or the file `usage_file` changes.
pub fn files(config_dir: PathBuf, usage_file: PathBuf) -> Subscription<()> {
    Subscription::run_with((config_dir, usage_file), |(config_dir, usage_file)| {
        let (config_dir, usage_file) = (config_dir.clone(), usage_file.clone());
        channel(16, move |mut output: mpsc::Sender<()>| async move {
            let (tx, mut rx) = mpsc::unbounded::<()>();
            let usage_dir = usage_file.parent().map(PathBuf::from).unwrap_or_default();
            let usage_name = usage_file.file_name().map(|n| n.to_os_string());
            let cfg = config_dir.clone();
            let watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
                let Ok(ev) = res else { return };
                if ev.kind.is_access() {
                    return;
                }
                let relevant = ev.paths.iter().any(|p| {
                    p.starts_with(&cfg) || p.file_name().map(|n| n.to_os_string()) == usage_name
                });
                if relevant {
                    let _ = tx.unbounded_send(());
                }
            });
            let mut watcher = match watcher {
                Ok(w) => w,
                Err(e) => {
                    eprintln!("space-tether-applet: file watcher unavailable: {e}");
                    return std::future::pending().await;
                }
            };
            for dir in [&config_dir, &usage_dir] {
                let _ = std::fs::create_dir_all(dir);
                if let Err(e) = watcher.watch(dir, RecursiveMode::NonRecursive) {
                    eprintln!("space-tether-applet: cannot watch {}: {e}", dir.display());
                }
            }
            while rx.next().await.is_some() {
                // Coalesce bursts: an atomic write produces several events.
                tokio::time::sleep(std::time::Duration::from_millis(150)).await;
                while rx.try_recv().is_ok() {}
                if output.send(()).await.is_err() {
                    break;
                }
            }
            drop(watcher);
        })
    })
}
