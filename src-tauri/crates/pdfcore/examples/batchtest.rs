use pdfcore::batch::{self, BatchJob};
use std::path::Path;
fn main() -> anyhow::Result<()> {
    let core = pdfcore::Core::new(Path::new("/home/claude/pdf-editor/src-tauri/pdfium"))?;
    let _ = core;
    let files: Vec<String> = vec!["/tmp/cv/bin/twocol.pdf".into(), "/tmp/cv/bin/twocol_v2.pdf".into(), "/tmp/cv/bin/missing.pdf".into()];
    let deco: pdfcore::deco::DecoParams = serde_json::from_value(serde_json::json!({
        "kind": "watermark", "range": "", "subset": "all", "text": "대외비", "style": {"family": "Noto Sans CJK KR", "size": 72, "bold": true, "color": "#B39DDB"},
        "image": null, "image_scale": 50, "fill": null, "opacity": 0.3, "rotation": 45, "behind": false, "position": "mc", "offset_x": 0, "offset_y": 0,
        "margin": [36, 28, 36, 28], "hf": ["", "", "", "", "", ""], "num_format": "{n}", "num_style": "1", "start": 1, "prefix": "", "suffix": "", "digits": 6, "file_name": "", "text_scale": 60
    }))?;
    for action in ["deco", "rotate", "remove_annots", "security"] {
        let job = BatchJob { action: action.into(), deco: Some(deco.clone()), security: Some(pdfcore::security::Security { user_password: "1234".into(), owner_password: String::new(), allow_print: true, allow_copy: false, allow_modify: false, allow_annotate: true, allow_fill: true, allow_assemble: false }), rotate: 90, subset: "odd".into(), compress: None, password: String::new(), out_dir: "/tmp/cv/batch_out".into(), suffix: format!("_{action}"), overwrite: false };
        let r = batch::run(&files, &job, |d: usize, t: usize, f: &str| println!("  {d}/{t} {f}"));
        println!("{action}: {:?}", r.iter().map(|x| (x.output.clone(), x.error.clone())).collect::<Vec<_>>());
    }
    Ok(())
}
