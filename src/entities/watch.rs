use async_channel::Receiver;
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use std::path::PathBuf;

pub fn watch_repository(
    root: PathBuf,
    common: PathBuf,
) -> notify::Result<(RecommendedWatcher, Receiver<notify::Result<()>>)> {
    let (sender, receiver) = async_channel::bounded(1);
    let git_dir = common.clone();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        let change = match event {
            Ok(event) if event.kind.is_access() => return,
            Ok(event)
                if !event.paths.is_empty()
                    && event.paths.iter().all(|path| {
                        let Ok(relative) = path.strip_prefix(&git_dir) else {
                            return false;
                        };
                        relative.starts_with("objects")
                            || relative.starts_with("logs")
                            || relative.extension().is_some_and(|ext| ext == "lock")
                    }) =>
            {
                return;
            }
            Ok(_) => Ok(()),
            Err(error) => Err(error),
        };
        let _ = sender.try_send(change);
    })?;
    watcher.watch(&root, RecursiveMode::Recursive)?;
    if !common.starts_with(&root) {
        watcher.watch(&common, RecursiveMode::Recursive)?;
    }
    Ok((watcher, receiver))
}
