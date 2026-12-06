use clap::{Args, Parser, Subcommand};
use labelapp_core::{
    BlockKind, LabelDesign, LocalStore, StripRenderer, composite_tape_preview,
    default_e720bt_device_info,
};
use labelapp_printer::{PrintTarget, PrinterEvent, PrinterService, PrinterSnapshot};
use std::error::Error;
use std::fs::OpenOptions;
use std::io::{BufWriter, Write as _};
use std::path::{Path, PathBuf};

#[derive(Parser)]
#[command(
    version,
    about = "Design and print Brother P-Touch labels. Run without arguments to open the desktop app."
)]
pub(crate) struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Subcommand)]
pub(crate) enum Command {
    /// List saved LabelApp templates as JSON, including their TOML paths.
    Templates,
    /// Render a PNG preview without connecting to a printer.
    Render {
        #[command(flatten)]
        label: LabelArgs,
        /// New PNG file to write; existing files are not replaced.
        #[arg(short, long, value_name = "FILE")]
        output: PathBuf,
    },
    /// Print to a USB printer. This uses physical tape.
    Print {
        #[command(flatten)]
        label: LabelArgs,
    },
    /// Internal helper spawned before quitting to swap in a staged macOS bundle update.
    #[command(hide = true)]
    ApplyUpdate {
        #[arg(long)]
        pid: u32,
        #[arg(long)]
        source: PathBuf,
        #[arg(long)]
        target: PathBuf,
    },
}

#[derive(Args)]
pub(crate) struct LabelArgs {
    /// Make a single text label.
    #[arg(
        long,
        required_unless_present = "template",
        conflicts_with = "template"
    )]
    text: Option<String>,
    /// Use a LabelApp TOML template (including its print options).
    #[arg(long, value_name = "FILE")]
    template: Option<PathBuf>,
    /// Override the tape width (default: 12 mm for --text, or the template's width).
    #[arg(long, value_name = "MM", value_parser = tape_width)]
    tape_width: Option<u8>,
}

type CliResult<T = ()> = Result<T, Box<dyn Error>>;

fn tape_width(value: &str) -> Result<u8, &'static str> {
    match value.parse() {
        Ok(width @ (4 | 6 | 9 | 12 | 18 | 24 | 36)) => Ok(width),
        _ => Err("tape width must be 4, 6, 9, 12, 18, 24, or 36 mm"),
    }
}

impl LabelArgs {
    fn design(self) -> CliResult<LabelDesign> {
        let mut design = if let Some(path) = self.template {
            LocalStore::load_template_path(&path)
                .map_err(|err| format!("could not load {}: {err}", path.display()))?
        } else {
            let text = self.text.ok_or("provide --text or --template")?;
            if text.trim().is_empty() {
                return Err("label text cannot be blank".into());
            }
            let mut design = LabelDesign {
                name: text.clone(),
                ..Default::default()
            };
            if let Some(BlockKind::Text { content, .. }) =
                design.blocks.first_mut().map(|block| &mut block.kind)
            {
                *content = text;
            }
            design
        };
        if let Some(width) = self.tape_width {
            design.tape.width_mm = width;
        }
        Ok(design)
    }
}

impl Command {
    pub fn run(self) -> CliResult {
        match self {
            Self::Templates => {
                let templates = LocalStore::open_default()?.list_templates()?;
                let mut out = std::io::stdout().lock();
                serde_json::to_writer_pretty(&mut out, &templates)?;
                writeln!(out)?;
                Ok(())
            }
            Self::Render { label, output } => render_png(&label.design()?, &output),
            Self::Print { label } => print(&label.design()?),
            Self::ApplyUpdate {
                pid,
                source,
                target,
            } => {
                labelapp_updater::apply_staged_update(pid, &source, &target)?;
                Ok(())
            }
        }
    }
}

fn render_png(design: &LabelDesign, output: &Path) -> CliResult {
    let rendered = StripRenderer::new().render(design, &default_e720bt_device_info())?;
    for warning in &rendered.warnings {
        eprintln!("labelapp: warning: {warning}");
    }
    let image = composite_tape_preview(&rendered, design.tape, false)
        .into_rgba()
        .ok_or("invalid preview buffer dimensions")?;
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output)
        .map_err(|err| format!("could not create {}: {err}", output.display()))?;
    let mut writer = BufWriter::new(file);
    image.write_to(&mut writer, image::ImageFormat::Png)?;
    writer.flush()?;
    Ok(())
}

fn print(design: &LabelDesign) -> CliResult {
    let service = PrinterService::spawn();
    let printer = match service.events_rx.recv_blocking()? {
        PrinterEvent::Connected(printer) => printer,
        PrinterEvent::Disconnected => {
            return Err("no Brother P-Touch printer connected via USB".into());
        }
        _ => return Err("could not read printer status".into()),
    };
    let target = print_target(&printer, design.tape.width_mm)?;
    let jobs = StripRenderer::new().render_print_jobs(
        std::slice::from_ref(design),
        &printer.device_info(),
        design.print.copies,
    )?;
    let _cancellation = service.print_jobs(
        jobs,
        design.print.chain_print,
        design.print.effective_precut(),
        target,
    )?;
    while let Ok(event) = service.events_rx.recv_blocking() {
        match event {
            PrinterEvent::PrintProgress { current, total } => {
                eprintln!("Printing {current}/{total}…")
            }
            PrinterEvent::PrintFinished {
                printed,
                unconfirmed: false,
            } => {
                println!("Printed {printed} label(s).");
                return Ok(());
            }
            PrinterEvent::PrintFinished {
                printed,
                unconfirmed: true,
            } => {
                println!("Submitted {printed} label(s); printer did not confirm completion.");
                return Ok(());
            }
            PrinterEvent::PrintFailed(err) => return Err(err.into()),
            _ => {}
        }
    }
    Err("printer worker stopped before reporting the result".into())
}

fn print_target(printer: &PrinterSnapshot, media_width_mm: u8) -> CliResult<PrintTarget> {
    if let Some(err) = &printer.error_message {
        return Err(err.clone().into());
    }
    let tape = printer
        .loaded_tape()
        .ok_or("no cassette loaded in the printer")?;
    if tape.media_width != media_width_mm {
        return Err(format!(
            "label requires {media_width_mm} mm tape, but the printer has {} mm loaded",
            tape.media_width
        )
        .into());
    }
    Ok(PrintTarget {
        vid: printer.vid,
        pid: printer.pid,
        media_width_mm,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_requires_exactly_one_label_source() {
        for args in [
            vec!["labelapp", "print"],
            vec!["labelapp", "print", "--text", "A", "--template", "a.toml"],
            vec!["labelapp", "print", "--text", "A", "--tape-width", "0"],
            vec!["labelapp", "render", "--text", "A"],
        ] {
            assert!(Cli::try_parse_from(args).is_err());
        }
    }

    #[test]
    fn text_source_replaces_default_content_and_applies_width() {
        let cli = Cli::try_parse_from([
            "labelapp",
            "print",
            "--text",
            "Panel 7",
            "--tape-width",
            "18",
        ])
        .unwrap();
        let Some(Command::Print { label }) = cli.command else {
            panic!("expected print")
        };
        let design = label.design().unwrap();
        assert_eq!(design.tape.width_mm, 18);
        assert!(
            matches!(&design.blocks[0].kind, BlockKind::Text { content, .. } if content == "Panel 7")
        );
    }
}
