use crate::app::LabelAppView;
use gpui_kit::assets::IconName;
use gpui_kit::component::command::{Command, CommandGroup, CommandItem, CommandState};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, Size, WindowExt as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use labelapp_components_ui::{HapticPattern, PreviewZoom, perform_haptic};
use labelapp_core::{BlockKind, BlockTextAlign, TapeSpec};
use std::rc::Rc;

type ExecFn = Rc<dyn Fn(&mut LabelAppView, &mut Window, &mut Context<LabelAppView>)>;

struct PaletteEntry {
    label: SharedString,
    shortcut: Option<&'static str>,
    icon: IconName,
    keywords: Vec<SharedString>,
    exec: ExecFn,
}

struct PaletteSection {
    heading: &'static str,
    entries: Vec<PaletteEntry>,
}

fn entry(
    label: impl Into<SharedString>,
    shortcut: Option<&'static str>,
    icon: IconName,
    keywords: &[&'static str],
    exec: impl Fn(&mut LabelAppView, &mut Window, &mut Context<LabelAppView>) + 'static,
) -> PaletteEntry {
    PaletteEntry {
        label: label.into(),
        shortcut,
        icon,
        keywords: keywords.iter().copied().map(SharedString::from).collect(),
        exec: Rc::new(exec),
    }
}

pub(crate) fn open_command_palette(window: &mut Window, cx: &mut Context<LabelAppView>) {
    if window.has_active_dialog(cx) {
        return;
    }

    let view = cx.entity().clone();
    let sections = build_sections(view.read(cx));
    let command_state = cx.new(|cx| CommandState::new(window, cx));
    let initial_focus = std::cell::Cell::new(true);

    let sections = Rc::new(sections);
    window.open_dialog(cx, move |dialog, window, cx| {
        if initial_focus.replace(false) {
            command_state.focus_handle(cx).focus(window, cx);
        }

        let sections_for_confirm = sections.clone();
        let view_for_confirm = view.clone();

        let mut command = Command::new(&command_state)
            .with_size(Size::Large)
            .bordered(false)
            .max_h(px(360.))
            .placeholder("Type a command, font action, block, or template…")
            .on_confirm(move |ix, window, cx| {
                let exec = sections_for_confirm
                    .get(ix.section)
                    .and_then(|sec| sec.entries.get(ix.row))
                    .map(|item| item.exec.clone());
                window.close_dialog(cx);
                perform_haptic(HapticPattern::Alignment);
                if let Some(exec) = exec {
                    let view = view_for_confirm.clone();
                    window.defer(cx, move |window, cx| {
                        view.update(cx, |this, cx| exec(this, window, cx));
                    });
                }
            });

        for section in sections.iter() {
            let mut group = CommandGroup::new().label(section.heading);
            for item in &section.entries {
                let label = item.label.clone();
                let icon = item.icon;
                let shortcut = item.shortcut;
                let keywords = item.keywords.clone();

                group = group.item(
                    CommandItem::new()
                        .label(label.clone())
                        .keywords(keywords)
                        .child(move |_, cx| {
                            let theme = cx.theme();
                            h_flex()
                                .w_full()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(
                                    h_flex()
                                        .min_w_0()
                                        .items_center()
                                        .gap_2()
                                        .child(
                                            Icon::new(icon)
                                                .small()
                                                .text_color(theme.muted_foreground),
                                        )
                                        .child(
                                            div()
                                                .text_sm()
                                                .text_color(theme.foreground)
                                                .truncate()
                                                .child(label.clone()),
                                        ),
                                )
                                .when_some(shortcut, |this, keys| {
                                    this.child(
                                        div()
                                            .px_1p5()
                                            .py_0p5()
                                            .rounded(px(4.))
                                            .bg(theme.muted)
                                            .text_xs()
                                            .font_family(theme.mono_font_family.clone())
                                            .text_color(theme.muted_foreground)
                                            .child(keys),
                                    )
                                })
                        }),
                );
            }
            command = command.group(group);
        }

        dialog
            .title("Command Palette")
            .width(px(540.))
            .margin_top(px(72.))
            .close_button(true)
            .p_0()
            .child(command)
    });
}

fn build_sections(view: &LabelAppView) -> Vec<PaletteSection> {
    build_sections_inner(
        view.is_printing(),
        view.printer.is_none(),
        view.config.haptic_feedback,
        &view.templates,
    )
}

fn build_sections_inner(
    is_printing: bool,
    offline_tape_unlocked: bool,
    haptic_feedback: bool,
    templates: &[labelapp_core::TemplateSummary],
) -> Vec<PaletteSection> {
    let mut sections = Vec::new();

    sections.push(PaletteSection {
        heading: "Label & Print",
        entries: vec![
            entry(
                "New Label",
                Some("⌘N"),
                IconName::File,
                &["reset", "clear", "create"],
                |this, w, cx| this.new_design(w, cx),
            ),
            entry(
                if is_printing {
                    "Cancel Print"
                } else {
                    "Print Labels"
                },
                Some("⌘P / ⌘⏎"),
                IconName::Printer,
                &["print", "usb", "pt-e720bt"],
                |this, w, cx| this.print_or_cancel(w, cx),
            ),
            entry(
                "Focus Content Editor",
                Some("⌘⇧E"),
                IconName::CaseSensitive,
                &["edit", "text", "input", "type"],
                |this, w, cx| this.focus_primary_editor(w, cx),
            ),
            entry(
                "Save Template…",
                Some("⌘S"),
                IconName::Save,
                &["template", "toml"],
                |this, w, cx| this.open_save_template_dialog(w, cx),
            ),
            entry(
                "Open Template…",
                Some("⌘O"),
                IconName::FolderOpen,
                &["load", "file"],
                |this, w, cx| this.open_template_file(w, cx),
            ),
            entry(
                "Export PNG…",
                Some("⌘E"),
                IconName::Image,
                &["image", "save", "png"],
                |this, w, cx| this.export_preview_png(w, cx),
            ),
        ],
    });

    sections.push(PaletteSection {
        heading: "Typography & Block Formatting",
        entries: vec![
            entry(
                "Pick Font…",
                Some("⌘T"),
                IconName::CaseSensitive,
                &["font", "typeface", "family", "typography"],
                |this, w, cx| this.open_font_picker(w, cx),
            ),
            entry(
                "Auto-fit Font Size",
                Some("⌘⌥0"),
                IconName::Maximize,
                &["font", "size", "auto"],
                |this, w, cx| {
                    this.update_selected_text(|s| *s.font_size_px = None, w, cx);
                },
            ),
            entry(
                "Increase Font Size (+2 px)",
                Some("⌘⌥="),
                IconName::Plus,
                &["font", "bigger", "larger", "size"],
                |this, w, cx| this.step_font_size(2.0, w, cx),
            ),
            entry(
                "Decrease Font Size (-2 px)",
                Some("⌘⌥-"),
                IconName::Minus,
                &["font", "smaller", "size"],
                |this, w, cx| this.step_font_size(-2.0, w, cx),
            ),
            entry(
                "Cycle Text Alignment",
                Some("⌘⇧A"),
                IconName::TextAlignCenter,
                &["align", "left", "center", "right"],
                |this, w, cx| this.cycle_text_align(w, cx),
            ),
            entry(
                "Align Text Left",
                None,
                IconName::TextAlignStart,
                &["align", "left"],
                |this, w, cx| {
                    this.update_selected_text(|s| *s.align = BlockTextAlign::Left, w, cx);
                },
            ),
            entry(
                "Align Text Center",
                None,
                IconName::TextAlignCenter,
                &["align", "center"],
                |this, w, cx| {
                    this.update_selected_text(|s| *s.align = BlockTextAlign::Center, w, cx);
                },
            ),
            entry(
                "Align Text Right",
                None,
                IconName::TextAlignEnd,
                &["align", "right"],
                |this, w, cx| {
                    this.update_selected_text(|s| *s.align = BlockTextAlign::Right, w, cx);
                },
            ),
            entry(
                "Toggle Invert Ink",
                Some("⌘⇧I"),
                IconName::Contrast,
                &["badge", "negative", "invert"],
                |this, w, cx| this.toggle_block_invert(w, cx),
            ),
            entry(
                "Toggle Center Vertically",
                Some("⌘⇧C"),
                IconName::AlignCenterVertical,
                &["vertical", "center", "cut mark"],
                |this, w, cx| this.toggle_block_center_or_cut(w, cx),
            ),
        ],
    });

    sections.push(PaletteSection {
        heading: "Blocks & Strip",
        entries: vec![
            entry(
                "Add Text Block",
                Some("⌘⌥1"),
                IconName::CaseSensitive,
                &["insert", "text", "block"],
                |this, w, cx| this.add_block_and_focus(BlockKind::default_text(), w, cx),
            ),
            entry(
                "Add QR Code Block",
                Some("⌘⌥2"),
                IconName::QrCode,
                &["insert", "qr", "code"],
                |this, w, cx| this.add_block_and_focus(BlockKind::default_qr(), w, cx),
            ),
            entry(
                "Add Barcode Block",
                Some("⌘⌥3"),
                IconName::Barcode,
                &["insert", "barcode", "code128", "ean13"],
                |this, w, cx| this.add_block_and_focus(BlockKind::default_barcode(), w, cx),
            ),
            entry(
                "Add Image Block",
                Some("⌘⌥4"),
                IconName::Image,
                &["insert", "image", "svg", "logo"],
                |this, w, cx| this.add_block_and_focus(BlockKind::default_image(), w, cx),
            ),
            entry(
                "Add Spacer Block",
                Some("⌘⌥5"),
                IconName::MoveHorizontal,
                &["insert", "spacer", "gap", "cut"],
                |this, w, cx| this.add_block_and_focus(BlockKind::default_spacer(), w, cx),
            ),
            entry(
                "Focus Blocks List",
                Some("⌘⇧B"),
                IconName::List,
                &["sidebar", "blocks"],
                |this, w, cx| this.focus_blocks_list(w, cx),
            ),
            entry(
                "Select Previous Block",
                Some("⌘⌥["),
                IconName::ArrowUp,
                &["block", "previous"],
                |this, w, cx| this.step_selected_block(-1, true, w, cx),
            ),
            entry(
                "Select Next Block",
                Some("⌘⌥]"),
                IconName::ArrowDown,
                &["block", "next"],
                |this, w, cx| this.step_selected_block(1, true, w, cx),
            ),
            entry(
                "Move Block Earlier",
                Some("⌃⌘↑"),
                IconName::ArrowUp,
                &["reorder", "move", "up"],
                |this, w, cx| this.move_selected_block(-1, w, cx),
            ),
            entry(
                "Move Block Later",
                Some("⌃⌘↓"),
                IconName::ArrowDown,
                &["reorder", "move", "down"],
                |this, w, cx| this.move_selected_block(1, w, cx),
            ),
            entry(
                "Toggle Block Visibility",
                Some("⌘⇧H"),
                IconName::Eye,
                &["hide", "show", "enable", "disable"],
                |this, w, cx| this.toggle_selected_block_enabled(w, cx),
            ),
            entry(
                "Remove Selected Block",
                Some("⌘⇧⌫"),
                IconName::Trash,
                &["delete", "remove"],
                |this, w, cx| this.remove_selected_block(w, cx),
            ),
        ],
    });

    let mut tape_entries = vec![
        entry(
            "Cycle Tape Width",
            Some("⌘⇧T"),
            IconName::Ruler,
            &["tape", "width", "mm", "cassette"],
            |this, w, cx| this.cycle_tape_width(w, cx),
        ),
        entry(
            "Zoom to Fit",
            Some("⌘0"),
            IconName::Maximize,
            &["zoom", "fit"],
            |this, _, cx| this.set_zoom(PreviewZoom::Fit, cx),
        ),
        entry(
            "Zoom 1× (Actual Size)",
            Some("⌘1"),
            IconName::ZoomIn,
            &["zoom", "100%"],
            |this, _, cx| this.set_zoom(PreviewZoom::Scale100, cx),
        ),
        entry(
            "Zoom 2×",
            Some("⌘2"),
            IconName::ZoomIn,
            &["zoom", "200%"],
            |this, _, cx| this.set_zoom(PreviewZoom::Scale200, cx),
        ),
        entry(
            "Zoom 3×",
            Some("⌘3"),
            IconName::ZoomIn,
            &["zoom", "300%"],
            |this, _, cx| this.set_zoom(PreviewZoom::Scale300, cx),
        ),
        entry(
            "Toggle Pixel Grid",
            Some("⌘'"),
            IconName::Grid2x2,
            &["grid", "180dpi", "pixels"],
            |this, w, cx| this.toggle_pixel_grid(w, cx),
        ),
        entry(
            "Toggle Batch Panel",
            Some("⌘B"),
            IconName::Layers,
            &["batch", "sequence", "list"],
            |this, _, cx| this.toggle_batch(cx),
        ),
        entry(
            "Previous Batch Label",
            Some("⌘⇧["),
            IconName::ChevronLeft,
            &["batch", "prev"],
            |this, w, cx| this.step_batch_preview(-1, w, cx),
        ),
        entry(
            "Next Batch Label",
            Some("⌘⇧]"),
            IconName::ChevronRight,
            &["batch", "next"],
            |this, w, cx| this.step_batch_preview(1, w, cx),
        ),
        entry(
            "Toggle Left Sidebar",
            Some("⌘\\"),
            IconName::PanelLeft,
            &["sidebar", "blocks"],
            |this, _, cx| this.toggle_sidebar(cx),
        ),
        entry(
            "Toggle Right Inspector",
            Some("⌘⇧\\"),
            IconName::PanelRight,
            &["inspector", "properties"],
            |this, _, cx| this.toggle_inspector(cx),
        ),
        entry(
            "Browse Library",
            Some("⌘⇧L"),
            IconName::BookOpen,
            &["templates", "history"],
            |this, _, cx| this.show_library(cx),
        ),
        entry(
            "Refresh USB Printer",
            Some("⌘R"),
            IconName::RefreshCw,
            &["usb", "scan", "printer"],
            |this, _, cx| this.refresh_printer(cx),
        ),
        entry(
            "Feed & Cut Tape",
            Some("⌘K"),
            IconName::Scissors,
            &["cut", "feed", "printer"],
            |this, _, cx| this.feed_and_cut(cx),
        ),
        entry(
            if haptic_feedback {
                "Disable Trackpad Haptic Feedback"
            } else {
                "Enable Trackpad Haptic Feedback"
            },
            None,
            IconName::Vibrate,
            &["haptic", "trackpad", "tactile", "force touch"],
            |this, _, cx| this.toggle_haptic_feedback(cx),
        ),
        entry(
            "Settings…",
            Some("⌘,"),
            IconName::Settings,
            &["preferences", "appearance", "font", "haptic", "cli"],
            |_, _, cx| crate::settings::open_settings(cx),
        ),
        entry(
            "Check for Updates…",
            None,
            IconName::RefreshCw,
            &["update", "version", "release", "github", "upgrade"],
            |this, w, cx| this.check_for_updates(true, w, cx),
        ),
        entry(
            "Keyboard Shortcuts & Gestures",
            Some("⌘/"),
            IconName::Keyboard,
            &["help", "shortcuts", "trackpad"],
            |this, w, cx| this.open_shortcuts_dialog(w, cx),
        ),
    ];

    if offline_tape_unlocked {
        for &w_mm in TapeSpec::supported_widths_mm() {
            tape_entries.push(entry(
                format!("Tape Width: {w_mm} mm"),
                None,
                IconName::Ruler,
                &["tape", "width", "cassette", "simulator"],
                move |this, w, cx| this.set_tape_width(w_mm, w, cx),
            ));
        }
        for &(preset_name, spec) in TapeSpec::preset_catalog() {
            tape_entries.push(entry(
                format!("Tape Color: {preset_name}"),
                None,
                IconName::Palette,
                &["tape", "color", "cassette", "simulator"],
                move |this, w, cx| {
                    let next = TapeSpec {
                        width_mm: this.design().tape.width_mm,
                        tape_color: spec.tape_color,
                        text_color: spec.text_color,
                    };
                    this.set_tape_preset(next, w, cx);
                },
            ));
        }
    }

    sections.push(PaletteSection {
        heading: "Tape, View & Printer",
        entries: tape_entries,
    });

    if !templates.is_empty() {
        sections.push(PaletteSection {
            heading: "Load Saved Template",
            entries: templates
                .iter()
                .map(|tpl| {
                    let slug = tpl.slug.clone();
                    entry(
                        format!("Template: {} ({} mm)", tpl.name, tpl.tape_width_mm),
                        None,
                        IconName::FileText,
                        &["template", "load"],
                        move |this, w, cx| this.load_template(&slug, w, cx),
                    )
                })
                .collect(),
        });
    }

    sections
}

#[cfg(test)]
mod tests {
    use super::build_sections_inner;
    use labelapp_core::TemplateSummary;
    use std::path::PathBuf;

    #[test]
    fn palette_includes_font_block_tape_haptic_and_template_commands() {
        let templates = vec![TemplateSummary {
            slug: "rack-port".into(),
            name: "Rack Port".into(),
            tape_width_mm: 12,
            block_count: 2,
            path: PathBuf::from("rack-port.toml"),
        }];
        let sections = build_sections_inner(false, true, true, &templates);
        let labels: Vec<String> = sections
            .iter()
            .flat_map(|s| s.entries.iter().map(|e| e.label.to_string()))
            .collect();

        assert!(labels.contains(&"Pick Font…".to_string()));
        assert!(labels.contains(&"Print Labels".to_string()));
        assert!(labels.contains(&"Add Text Block".to_string()));
        assert!(labels.contains(&"Add QR Code Block".to_string()));
        assert!(labels.contains(&"Disable Trackpad Haptic Feedback".to_string()));
        assert!(labels.contains(&"Tape Width: 12 mm".to_string()));
        assert!(labels.contains(&"Template: Rack Port (12 mm)".to_string()));
    }

    #[test]
    fn palette_hides_simulator_tape_entries_when_usb_printer_connected() {
        let sections = build_sections_inner(true, false, false, &[]);
        let labels: Vec<String> = sections
            .iter()
            .flat_map(|s| s.entries.iter().map(|e| e.label.to_string()))
            .collect();

        assert!(labels.contains(&"Cancel Print".to_string()));
        assert!(labels.contains(&"Enable Trackpad Haptic Feedback".to_string()));
        assert!(!labels.iter().any(|l| l.starts_with("Tape Width:")));
        assert!(!labels.iter().any(|l| l.starts_with("Template:")));
    }
}
