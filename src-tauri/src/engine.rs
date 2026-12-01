//! A dedicated thread owns PDFium and all open documents; everything else talks to it via jobs.

use pdfcore::Core;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Sender};
use std::sync::Mutex;

type Job = Box<dyn FnOnce(&mut Option<Core>, &Option<String>) + Send>;

pub struct Engine {
    tx: Mutex<Sender<Job>>,
}

impl Engine {
    pub fn start(lib_dirs: Vec<PathBuf>) -> Engine {
        let (tx, rx) = channel::<Job>();
        std::thread::Builder::new()
            .name("pdf-engine".into())
            .stack_size(16 * 1024 * 1024)
            .spawn(move || {
                // printer drivers may show dialogs (e.g. "Microsoft Print to PDF") from this thread
                pdfcore::print::com_init();
                let mut err = None;
                let mut core = None;
                for d in &lib_dirs {
                    match Core::new(d) {
                        Ok(c) => {
                            core = Some(c);
                            err = None;
                            break;
                        }
                        Err(e) => err = Some(format!("{e:#}")),
                    }
                }
                while let Ok(job) = rx.recv() {
                    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| job(&mut core, &err)));
                    if r.is_err() {
                        eprintln!("engine job panicked");
                    }
                }
            })
            .expect("engine thread");
        Engine { tx: Mutex::new(tx) }
    }

    /// Run `f` on the engine thread and wait for the result (blocking).
    pub fn call<T: Send + 'static>(&self, f: impl FnOnce(&mut Core) -> anyhow::Result<T> + Send + 'static) -> Result<T, String> {
        let (rtx, rrx) = channel::<Result<T, String>>();
        let job: Job = Box::new(move |core, err| {
            let res = match core.as_mut() {
                Some(c) => f(c).map_err(|e| format!("{e:#}")),
                None => Err(format!("PDF 엔진을 시작할 수 없음: {}", err.clone().unwrap_or_default())),
            };
            let _ = rtx.send(res);
        });
        self.tx.lock().unwrap().send(job).map_err(|_| "PDF 엔진이 중지됨".to_string())?;
        rrx.recv().unwrap_or_else(|_| Err("작업 중 오류가 발생함 (엔진 응답 없음)".into()))
    }

    /// Like [run] but lends `v` to the job and always gives it back (also when the job fails).
    pub async fn call_with<V: Send + 'static, T: Send + 'static>(&'static self, v: V, f: impl FnOnce(&mut Core, &V) -> anyhow::Result<T> + Send + 'static) -> (Result<T, String>, V) {
        let (rtx, rrx) = channel::<(Result<T, String>, V)>();
        let job: Job = Box::new(move |core, err| {
            let res = match core.as_mut() {
                Some(c) => f(c, &v).map_err(|e| format!("{e:#}")),
                None => Err(format!("PDF 엔진을 시작할 수 없음: {}", err.clone().unwrap_or_default())),
            };
            let _ = rtx.send((res, v));
        });
        let tx = self.tx.lock().unwrap().clone();
        tauri::async_runtime::spawn_blocking(move || {
            if tx.send(job).is_err() {
                panic!("PDF 엔진이 중지됨");
            }
            rrx.recv().expect("engine reply")
        })
        .await
        .expect("engine job")
    }

    /// Async wrapper: runs the blocking call on the blocking thread pool.
    pub async fn run<T: Send + 'static>(&'static self, f: impl FnOnce(&mut Core) -> anyhow::Result<T> + Send + 'static) -> Result<T, String> {
        tauri::async_runtime::spawn_blocking(move || self.call(f)).await.map_err(|e| format!("{e}"))?
    }
}
