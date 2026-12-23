//! DXFクリック抽出の最小試作。
//! - DXFから文字（TEXT/MTEXT）と寸法（DIMENSION）を取り出す
//! - クリック座標に一番近いものを探す
//! - 番号付けはJSONに保存し、見せる用にDXFへ書き出す

use std::env;
use std::fs;
use std::process::ExitCode;

#[derive(Debug, Clone)]
struct Entity {
    kind: String,
    layer: String,
    text: String,
    x: f64,
    y: f64,
    measurement: Option<f64>,
}

fn parse_dxf(content: &str) -> Vec<Entity> {
    let lines: Vec<&str> = content.lines().collect();
    let mut pairs: Vec<(i32, String)> = Vec::new();
    let mut i = 0;
    while i + 1 < lines.len() {
        if let Ok(code) = lines[i].trim().parse::<i32>() {
            pairs.push((code, lines[i + 1].trim_end().to_string()));
            i += 2;
        } else {
            i += 1;
        }
    }

    let mut entities = Vec::new();
    let mut cur: Option<Entity> = None;
    let mut in_entities = false;
    let mut pending_section = false;

    for (code, value) in &pairs {
        match *code {
            0 => {
                if let Some(e) = cur.take() {
                    if !e.text.is_empty() || e.measurement.is_some() {
                        entities.push(e);
                    }
                }
                match value.as_str() {
                    "SECTION" => pending_section = true,
                    "ENDSEC" => in_entities = false,
                    "TEXT" | "MTEXT" | "DIMENSION" if in_entities => {
                        cur = Some(Entity {
                            kind: value.clone(),
                            layer: String::new(),
                            text: String::new(),
                            x: 0.0,
                            y: 0.0,
                            measurement: None,
                        });
                    }
                    _ => {}
                }
            }
            2 if pending_section => {
                in_entities = value == "ENTITIES";
                pending_section = false;
            }
            _ => {
                if let Some(e) = cur.as_mut() {
                    match *code {
                        8 => e.layer = value.clone(),
                        1 => e.text = value.clone(),
                        10 => e.x = value.parse().unwrap_or(0.0),
                        20 => e.y = value.parse().unwrap_or(0.0),
                        42 => e.measurement = value.parse().ok(),
                        _ => {}
                    }
                }
            }
        }
    }
    if let Some(e) = cur.take() {
        if !e.text.is_empty() || e.measurement.is_some() {
            entities.push(e);
        }
    }
    entities
}

fn nearest(entities: &[Entity], x: f64, y: f64) -> Option<(&Entity, f64)> {
    entities
        .iter()
        .map(|e| (e, ((e.x - x).powi(2) + (e.y - y).powi(2)).sqrt()))
        .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap())
}

fn json_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

/// JSONは自前の単純形式: 1行1件のJSONオブジェクトを配列で持つ。
fn load_annotations(path: &str) -> Vec<String> {
    match fs::read_to_string(path) {
        Ok(s) => s
            .lines()
            .map(|l| l.trim().trim_end_matches(',').to_string())
            .filter(|l| l.starts_with('{'))
            .collect(),
        Err(_) => Vec::new(),
    }
}

fn save_annotations(path: &str, items: &[String]) -> std::io::Result<()> {
    let mut out = String::from("[\n");
    for (i, item) in items.iter().enumerate() {
        out.push_str("  ");
        out.push_str(item);
        if i + 1 < items.len() {
            out.push(',');
        }
        out.push('\n');
    }
    out.push_str("]\n");
    fs::write(path, out)
}

fn field_f64(item: &str, key: &str) -> Option<f64> {
    let pat = format!("\"{key}\":");
    let start = item.find(&pat)? + pat.len();
    let rest = item[start..].trim_start();
    let end = rest
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
        .unwrap_or(rest.len());
    rest[..end].parse().ok()
}

fn export_dxf(dxf: &str, annotations: &[String]) -> String {
    let mut inserts = String::new();
    for (i, item) in annotations.iter().enumerate() {
        let x = field_f64(item, "x").unwrap_or(0.0);
        let y = field_f64(item, "y").unwrap_or(0.0);
        inserts.push_str(&format!(
            "  0\nTEXT\n  8\nANNOTATION\n 10\n{x}\n 20\n{y}\n 40\n5.0\n  1\n({})\n",
            i + 1
        ));
    }
    // ENTITIESセクションの最後のENDSECの前に差し込む
    if let Some(pos) = dxf.rfind("ENDSEC") {
        let line_start = dxf[..pos].rfind('\n').map(|p| p + 1).unwrap_or(0);
        // ENDSECの前の "  0" 行も含めて戻る
        let before = &dxf[..line_start];
        let code_start = before
            .trim_end()
            .rfind('\n')
            .map(|p| p + 1)
            .unwrap_or(0);
        let mut out = String::new();
        out.push_str(&dxf[..code_start]);
        out.push_str(&inserts);
        out.push_str(&dxf[code_start..]);
        out
    } else {
        format!("{dxf}{inserts}")
    }
}

fn usage() {
    eprintln!("使い方:");
    eprintln!("  dxf-balloon list <file.dxf>");
    eprintln!("  dxf-balloon nearest <file.dxf> <x> <y>");
    eprintln!("  dxf-balloon annotate <file.dxf> <x> <y> <annotations.json>");
    eprintln!("  dxf-balloon export <file.dxf> <annotations.json> <out.dxf>");
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    if args.len() < 3 {
        usage();
        return ExitCode::FAILURE;
    }
    let cmd = args[1].as_str();
    let dxf_path = &args[2];
    let content = match fs::read_to_string(dxf_path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("DXFを読めません: {e}");
            return ExitCode::FAILURE;
        }
    };
    let entities = parse_dxf(&content);

    match cmd {
        "list" => {
            for e in &entities {
                println!(
                    "{}\t{}\t({:.2}, {:.2})\t{}\t{}",
                    e.kind,
                    e.layer,
                    e.x,
                    e.y,
                    e.text,
                    e.measurement.map(|m| m.to_string()).unwrap_or_default()
                );
            }
            println!("合計 {} 件", entities.len());
            ExitCode::SUCCESS
        }
        "nearest" if args.len() == 5 => {
            let x: f64 = args[3].parse().unwrap_or(0.0);
            let y: f64 = args[4].parse().unwrap_or(0.0);
            match nearest(&entities, x, y) {
                Some((e, d)) => {
                    println!(
                        "一番近い: {} 「{}」 位置({:.2}, {:.2}) 距離{:.2} 測定値{}",
                        e.kind,
                        e.text,
                        e.x,
                        e.y,
                        d,
                        e.measurement.map(|m| m.to_string()).unwrap_or_else(|| "-".into())
                    );
                    ExitCode::SUCCESS
                }
                None => {
                    eprintln!("文字・寸法が見つかりません");
                    ExitCode::FAILURE
                }
            }
        }
        "annotate" if args.len() == 6 => {
            let x: f64 = args[3].parse().unwrap_or(0.0);
            let y: f64 = args[4].parse().unwrap_or(0.0);
            let json_path = &args[5];
            match nearest(&entities, x, y) {
                Some((e, d)) => {
                    let mut items = load_annotations(json_path);
                    let number = items.len() + 1;
                    let item = format!(
                        "{{\"number\": {number}, \"x\": {x}, \"y\": {y}, \"kind\": \"{}\", \"text\": \"{}\", \"measurement\": {}, \"distance\": {:.3}, \"source\": \"{}\"}}",
                        e.kind,
                        json_escape(&e.text),
                        e.measurement.map(|m| m.to_string()).unwrap_or_else(|| "null".into()),
                        d,
                        json_escape(dxf_path)
                    );
                    items.push(item);
                    if let Err(err) = save_annotations(json_path, &items) {
                        eprintln!("JSONを書けません: {err}");
                        return ExitCode::FAILURE;
                    }
                    println!("番号{number} を付けました: 「{}」", e.text);
                    ExitCode::SUCCESS
                }
                None => {
                    eprintln!("文字・寸法が見つかりません");
                    ExitCode::FAILURE
                }
            }
        }
        "export" if args.len() == 5 => {
            let items = load_annotations(&args[3]);
            let out = export_dxf(&content, &items);
            match fs::write(&args[4], out) {
                Ok(()) => {
                    println!("番号{}件を書き出しました: {}", items.len(), args[4]);
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("書き出せません: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        _ => {
            usage();
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = include_str!("../examples/sample.dxf");

    #[test]
    fn parses_text_and_dimension() {
        let entities = parse_dxf(SAMPLE);
        assert_eq!(entities.len(), 3);
        assert!(entities.iter().any(|e| e.text == "SUS304"));
        assert!(entities
            .iter()
            .any(|e| e.kind == "DIMENSION" && e.measurement == Some(50.0)));
    }

    #[test]
    fn nearest_picks_closest() {
        let entities = parse_dxf(SAMPLE);
        let (e, _) = nearest(&entities, 11.0, 21.0).unwrap();
        assert_eq!(e.text, "SUS304");
    }

    #[test]
    fn export_inserts_annotation_text() {
        let items = vec![
            "{\"number\": 1, \"x\": 10, \"y\": 20, \"text\": \"SUS304\"}".to_string(),
        ];
        let out = export_dxf(SAMPLE, &items);
        assert!(out.contains("ANNOTATION"));
        assert!(out.contains("(1)"));
        // 書き出したDXFを読み戻しても壊れていない
        let entities = parse_dxf(&out);
        assert!(entities.iter().any(|e| e.text == "(1)"));
    }
}
