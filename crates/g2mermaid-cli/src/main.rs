//! `g2mermaid` command-line tool. Run `g2mermaid --help`.

use clap::Parser;
use g2mermaid::{EdgeStyle, Format, Options, Theme};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Parser, Debug)]
#[command(name = "g2mermaid", version, about = "Render Mermaid diagrams to SVG, PNG, PDF or JSON, in pure Rust.")]
struct Cli {
    /// Input files (`.mmd`, or Markdown with ```mermaid blocks). `-` or nothing reads stdin.
    inputs: Vec<PathBuf>,

    /// Output file (single input). Format is taken from the extension unless --format is given.
    /// `-` writes to stdout.
    #[arg(short, long)]
    output: Option<PathBuf>,

    /// Output directory for several inputs (each written as `NAME.FORMAT`).
    #[arg(short = 'd', long)]
    out_dir: Option<PathBuf>,

    /// Output format: svg, png, pdf or json.
    #[arg(short, long)]
    format: Option<String>,

    /// Theme: light, dark, neutral, mono, or a path to a TOML/JSON theme file.
    #[arg(short, long)]
    theme: Option<String>,

    /// Background color (e.g. "#ffffff"). Default: transparent.
    #[arg(short, long)]
    background: Option<String>,

    /// Edge style: orthogonal, curved or straight.
    #[arg(short, long, default_value = "orthogonal")]
    edges: String,

    /// PNG pixel density.
    #[arg(short, long, default_value_t = 2.0)]
    scale: f32,

    /// Wrap labels at this width in px (0 = only break where the source does).
    #[arg(short, long, default_value_t = 200.0)]
    wrap: f64,

    /// Ignore `theme`/`themeVariables` written in the diagram source.
    #[arg(long)]
    ignore_source_config: bool,

    /// Don't load system fonts for PNG/PDF (faster; only the embedded font is used).
    #[arg(long)]
    no_system_fonts: bool,

    /// Print the built-in theme as TOML (a starting point for a custom theme) and exit.
    #[arg(long, value_name = "NAME")]
    dump_theme: Option<String>,
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("g2mermaid: {e}");
            ExitCode::FAILURE
        }
    }
}

fn load_theme(spec: &str) -> Result<Theme, String> {
    if let Some(t) = Theme::by_name(spec) {
        return Ok(t);
    }
    let p = Path::new(spec);
    let text = std::fs::read_to_string(p).map_err(|e| {
        format!("theme `{spec}` is not a built-in theme ({}) and could not be read: {e}", Theme::BUILTIN.join(", "))
    })?;
    if p.extension().is_some_and(|x| x == "json") {
        serde_json_from(&text)
    } else {
        toml::from_str(&text).map_err(|e| format!("theme file {spec}: {e}"))
    }
}

fn serde_json_from(text: &str) -> Result<Theme, String> {
    serde_json::from_str(text).map_err(|e| format!("theme JSON: {e}"))
}

/// Extract ```mermaid fenced blocks from Markdown. Plain `.mmd` text is returned whole.
fn diagrams_in(text: &str, is_markdown: bool) -> Vec<String> {
    if !is_markdown {
        return vec![text.to_string()];
    }
    let mut out = Vec::new();
    let mut cur: Option<String> = None;
    for line in text.lines() {
        let t = line.trim_start();
        match &mut cur {
            None if t.starts_with("```mermaid") || t.starts_with("~~~mermaid") => cur = Some(String::new()),
            Some(buf) if t.starts_with("```") || t.starts_with("~~~") => {
                out.push(std::mem::take(buf));
                cur = None;
            }
            Some(buf) => {
                buf.push_str(line);
                buf.push('\n');
            }
            None => {}
        }
    }
    out
}

fn run(cli: Cli) -> Result<(), String> {
    if let Some(name) = &cli.dump_theme {
        let t = load_theme(name)?;
        print!("{}", toml::to_string_pretty(&t).map_err(|e| e.to_string())?);
        return Ok(());
    }
    let mut opts = Options::default();
    if let Some(t) = &cli.theme {
        opts.theme = Some(load_theme(t)?);
    }
    opts.background = cli.background.clone();
    opts.layout.spacing.edge_style = EdgeStyle::parse(&cli.edges)
        .ok_or_else(|| format!("unknown edge style `{}` (orthogonal, curved, straight)", cli.edges))?;
    opts.png_scale = cli.scale;
    opts.layout.wrap_width = (cli.wrap > 0.0).then_some(cli.wrap);
    opts.use_source_config = !cli.ignore_source_config;
    opts.system_fonts = !cli.no_system_fonts;

    let explicit_format = match &cli.format {
        Some(f) => {
            Some(Format::from_extension(f).ok_or_else(|| format!("unknown format `{f}` (svg, png, pdf, json)"))?)
        }
        None => None,
    };

    // Gather (name, source) jobs.
    let mut jobs: Vec<(String, String)> = Vec::new();
    let stdin_only = cli.inputs.is_empty() || (cli.inputs.len() == 1 && cli.inputs[0] == Path::new("-"));
    if stdin_only {
        let mut s = String::new();
        std::io::stdin().read_to_string(&mut s).map_err(|e| e.to_string())?;
        jobs.push(("diagram".into(), s));
    } else {
        for p in &cli.inputs {
            let text = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
            let md = p.extension().is_some_and(|x| x == "md" || x == "markdown");
            let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("diagram").to_string();
            let blocks = diagrams_in(&text, md);
            if md && blocks.is_empty() {
                eprintln!("g2mermaid: {}: no ```mermaid blocks found", p.display());
            }
            let many = blocks.len() > 1;
            for (i, b) in blocks.into_iter().enumerate() {
                jobs.push((if many { format!("{stem}-{}", i + 1) } else { stem.clone() }, b));
            }
        }
    }

    if jobs.len() > 1 && cli.output.is_some() {
        return Err("several diagrams: use --out-dir instead of --output".into());
    }

    let mut failed = 0;
    for (name, src) in &jobs {
        let (target, format): (Option<PathBuf>, Format) = match (&cli.output, &cli.out_dir) {
            (Some(o), _) if o == Path::new("-") => (None, explicit_format.unwrap_or(Format::Svg)),
            (Some(o), _) => {
                let f = explicit_format
                    .or_else(|| o.extension().and_then(|e| e.to_str()).and_then(Format::from_extension))
                    .unwrap_or(Format::Svg);
                (Some(o.clone()), f)
            }
            (None, Some(d)) => {
                let f = explicit_format.unwrap_or(Format::Svg);
                std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
                (Some(d.join(format!("{name}.{}", ext(f)))), f)
            }
            (None, None) if stdin_only => (None, explicit_format.unwrap_or(Format::Svg)),
            (None, None) => {
                let f = explicit_format.unwrap_or(Format::Svg);
                let base = cli
                    .inputs
                    .iter()
                    .find(|p| p.file_stem().and_then(|s| s.to_str()).is_some_and(|s| name.starts_with(s)));
                let dir = base.and_then(|b| b.parent()).unwrap_or(Path::new("."));
                (Some(dir.join(format!("{name}.{}", ext(f)))), f)
            }
        };
        match g2mermaid::render(src, format, &opts) {
            Ok(bytes) => match &target {
                Some(path) => {
                    std::fs::write(path, &bytes).map_err(|e| format!("{}: {e}", path.display()))?;
                    eprintln!("wrote {}", path.display());
                }
                None => std::io::stdout().write_all(&bytes).map_err(|e| e.to_string())?,
            },
            Err(e) => {
                eprintln!("g2mermaid: {name}: {e}");
                failed += 1;
            }
        }
    }
    if failed > 0 {
        Err(format!("{failed} of {} diagrams failed", jobs.len()))
    } else {
        Ok(())
    }
}

fn ext(f: Format) -> &'static str {
    match f {
        Format::Svg => "svg",
        Format::Png => "png",
        Format::Pdf => "pdf",
        Format::Json => "json",
    }
}
