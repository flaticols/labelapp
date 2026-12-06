use crate::placeholders::placeholder_content;
use crate::sidebar::{render_right_sidebar, render_sidebar};
use gpui_kit::assets::IconName;
use gpui_kit::base::ElementExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState, TextareaState};
use gpui_kit::component::notification::{Notification, NotificationType};
use gpui_kit::component::resizable::{HandleEdge, resize_handle};
use gpui_kit::component::status_bar::StatusBar;
use gpui_kit::component::{
    ActiveTheme as _, Sizable as _, TitleBar, WindowExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use labelapp_components_ui::{
    AppTokens, BatchFilmstrip, BatchFilmstripItem, PreviewZoom, PrinterStatusPill,
    TapePreviewCanvas,
};
use labelapp_core::{
    AppConfig, BarcodeSymbology, BatchMode, BatchSpec, HistoryEntry, ImageBinarize, LabelBlock,
    LabelDesign, LocalStore, QrEcLevel, RenderedLabel, StripRenderer, TapeSpec, TemplateSummary,
    composite_tape_preview, default_e720bt_device_info, tape_palette,
};
use labelapp_printer::{PrintTarget, PrinterEvent, PrinterService, PrinterSnapshot};
use ptouch_core::CancellationToken;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

gpui_kit::actions!(
    labelapp,
    [
        PrintLabel,
        SaveTemplate,
        ExportPng,
        RefreshPrinter,
        FeedAndCut,
        ShowLibrary,
        ToggleBatch,
        ToggleSidebar,
        ToggleInspector,
        ZoomFit,
        Zoom100,
        Zoom200,
        Zoom300,
        TogglePixelGrid
    ]
);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarTab {
    Blocks,
    Library,
}

#[derive(Debug, Clone, Copy)]
pub struct TweakFolders {
    pub margins: bool,
    pub block: bool,
    pub telemetry: bool,
    pub actions: bool,
    pub tape_stock: bool,
    pub print_job: bool,
    pub batch_mode: bool,
}

impl Default for TweakFolders {
    fn default() -> Self {
        Self {
            block: true,
            tape_stock: false,
            margins: false,
            print_job: false,
            actions: false,
            telemetry: false,
            batch_mode: false,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DragSidebar {
    Left,
    Right,
}

impl Render for DragSidebar {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

struct PendingPrint {
    design: LabelDesign,
    printer_name: String,
    cancellation: CancellationToken,
}

impl PendingPrint {
    fn new(design: &LabelDesign, printer_name: &str, cancellation: CancellationToken) -> Self {
        Self {
            design: design.clone(),
            printer_name: printer_name.to_string(),
            cancellation,
        }
    }
}

pub struct TextPatch<'a> {
    pub font_family: &'a mut String,
    pub font_size_px: &'a mut Option<f32>,
    pub align: &'a mut labelapp_core::BlockTextAlign,
    pub vertical_margin_px: &'a mut u32,
    pub center_vertically: &'a mut bool,
    pub invert: &'a mut bool,
}

pub struct LabelAppView {
    pub focus_handle: FocusHandle,
    pub store: LocalStore,
    pub config: AppConfig,

    pub design: LabelDesign,
    pub batch: BatchSpec,
    pub batch_labels: Vec<LabelDesign>,
    pub batch_error: Option<String>,
    pub batch_preview_index: usize,

    pub selected_block_id: u64,
    pub sidebar_tab: SidebarTab,
    pub left_sidebar_width: Pixels,
    pub right_sidebar_width: Pixels,
    main_split_bounds: Rc<Cell<Bounds<Pixels>>>,
    pub folders: TweakFolders,
    pub available_fonts: Vec<String>,

    pub text_area_state: Entity<TextareaState>,
    pub code_value_state: Entity<InputState>,
    pub code_caption_state: Entity<InputState>,
    pub batch_list_state: Entity<TextareaState>,
    pub font_search_state: Entity<InputState>,
    syncing_inputs: bool,

    pub renderer: StripRenderer,
    pub rendered: RenderedLabel,
    pub preview_image: Option<Arc<RenderImage>>,
    pub zoom: PreviewZoom,
    pub pixel_grid: bool,
    pub strip_width_history: Vec<f32>,
    pub printer_logs: Vec<String>,
    pub batch_filmstrip_items: Vec<BatchFilmstripItem>,

    pub templates: Vec<TemplateSummary>,
    pub history: Vec<HistoryEntry>,

    pub printer_service: PrinterService,
    pub printer: Option<PrinterSnapshot>,
    pending_print: Option<PendingPrint>,
    pub status_message: String,

    _subscriptions: Vec<Subscription>,
}

impl LabelAppView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let store = LocalStore::open_default().unwrap_or_else(|_| {
            LocalStore::open_at(std::env::temp_dir().join("labelapp-data"))
                .expect("open fallback store")
        });
        let config = store.load_config();
        let templates = store.list_templates().unwrap_or_default();
        let history = store.load_history();

        let design = LabelDesign {
            tape: config.offline_tape,
            ..Default::default()
        };
        let selected_block_id = design.blocks.first().map(|b| b.id).unwrap_or(1);

        let batch = BatchSpec::default();
        let batch_labels = batch
            .expand(&design)
            .unwrap_or_else(|_| vec![design.clone()]);

        let text_area_state = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("Type label text...")
                .auto_grow(1, 4)
        });
        let code_value_state =
            cx.new(|cx| InputState::new(window, cx).placeholder("Enter a value to encode…"));
        let code_caption_state =
            cx.new(|cx| InputState::new(window, cx).placeholder("Enter printed text…"));
        let batch_list_state = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("ETH-01\nETH-02\nETH-03")
                .auto_grow(3, 6)
        });
        let font_search_state =
            cx.new(|cx| InputState::new(window, cx).placeholder("Search fonts..."));

        let mut fonts = ptouch_render::font::list_fonts();
        if fonts.is_empty() {
            fonts = vec!["Helvetica".into(), "Menlo".into(), "Arial".into()];
        }

        let mut renderer = StripRenderer::new();
        let dev = default_e720bt_device_info();
        let rendered = renderer
            .render(&design, &dev)
            .expect("initial strip render");

        let printer_service = PrinterService::spawn();
        let events_rx = printer_service.events_rx.clone();

        let initial_len = rendered.length_mm;
        let initial_w = rendered.bitmap.width();
        let initial_h = rendered.printable_px;
        let initial_dpi = rendered.dpi;

        let mut view = Self {
            focus_handle: cx.focus_handle(),
            store,
            config,
            design,
            batch,
            batch_labels,
            batch_error: None,
            batch_preview_index: 0,

            selected_block_id,
            sidebar_tab: SidebarTab::Blocks,
            left_sidebar_width: px(248.),
            right_sidebar_width: px(280.),
            main_split_bounds: Rc::new(Cell::new(Bounds::default())),
            folders: TweakFolders::default(),
            available_fonts: fonts,
            text_area_state: text_area_state.clone(),
            code_value_state: code_value_state.clone(),
            code_caption_state: code_caption_state.clone(),
            batch_list_state: batch_list_state.clone(),
            font_search_state: font_search_state.clone(),
            syncing_inputs: false,
            renderer,
            rendered,
            preview_image: None,
            zoom: PreviewZoom::Fit,
            pixel_grid: false,
            strip_width_history: vec![initial_len],
            printer_logs: vec![
                format!(
                    "[{}] Render {initial_w}×{initial_h} @ {initial_dpi}dpi",
                    chrono::Local::now().format("%H:%M:%S")
                ),
                format!(
                    "[{}] Scanning USB for PT-E720BT…",
                    chrono::Local::now().format("%H:%M:%S")
                ),
            ],
            batch_filmstrip_items: Vec::new(),
            templates,
            history,
            printer_service,
            printer: None,
            pending_print: None,
            status_message: "Scanning USB for PT-E720BT…".to_string(),
            _subscriptions: Vec::new(),
        };

        let sub_text = cx.subscribe_in(
            &text_area_state,
            window,
            |this, state, event, window, cx| {
                if matches!(event, InputEvent::Change | InputEvent::Blur) {
                    let value = state.read(cx).value();
                    state.update(cx, |state, cx| {
                        let _ = state.set_tokens(placeholder_content(value.clone()), cx);
                    });
                    if matches!(event, InputEvent::Change) && !this.syncing_inputs {
                        this.on_text_input_changed(value.to_string(), window, cx);
                    }
                }
            },
        );
        for (input, edit_caption) in [(&code_value_state, false), (&code_caption_state, true)] {
            let subscription =
                cx.subscribe_in(input, window, move |this, state, event, window, cx| {
                    if matches!(event, InputEvent::Change | InputEvent::Blur) {
                        let value = state.read(cx).value();
                        state.update(cx, |state, cx| {
                            let _ = state.set_tokens(placeholder_content(value.clone()), cx);
                        });
                        if matches!(event, InputEvent::Change) && !this.syncing_inputs {
                            this.on_code_input_changed(value.to_string(), edit_caption, window, cx);
                        }
                    }
                });
            view._subscriptions.push(subscription);
        }
        let sub_batch = cx.subscribe_in(
            &batch_list_state,
            window,
            |this, state, event, window, cx| {
                if matches!(event, InputEvent::Change) && !this.syncing_inputs {
                    let val = state.read(cx).value().to_string();
                    this.on_batch_list_changed(val, window, cx);
                }
            },
        );
        let sub_font_search = cx.subscribe_in(&font_search_state, window, |_, _, event, _, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        view._subscriptions
            .extend([sub_text, sub_batch, sub_font_search]);

        view.sync_inputs_from_selection(window, cx);
        view.rebuild_preview(window, cx);
        view.focus_handle.focus(window, cx);
        view.sync_window_title(window);
        view.sync_menus(cx);

        // Bridge background USB worker events onto the GPUI main loop.
        let win_handle = window.window_handle();
        cx.spawn(async move |weak_view, cx| {
            while let Ok(evt) = events_rx.recv().await {
                let res = win_handle.update(cx, |_, window, cx| {
                    let _ = weak_view.update(cx, |this, cx| {
                        this.handle_printer_event(evt, window, cx);
                    });
                });
                if res.is_err() {
                    break;
                }
            }
        })
        .detach();

        view
    }

    pub fn is_printing(&self) -> bool {
        self.pending_print.is_some()
    }

    pub fn active_device_info(&self) -> ptouch_core::device::DeviceInfo {
        self.printer
            .as_ref()
            .map(PrinterSnapshot::device_info)
            .unwrap_or_else(default_e720bt_device_info)
    }

    pub fn selected_block(&self) -> Option<&LabelBlock> {
        self.design
            .blocks
            .iter()
            .find(|b| b.id == self.selected_block_id)
    }

    fn selected_block_mut(&mut self) -> Option<&mut LabelBlock> {
        let id = self.selected_block_id;
        self.design.blocks.iter_mut().find(|b| b.id == id)
    }

    pub fn select_block(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        if !self.design.blocks.iter().any(|block| block.id == id) {
            return;
        }
        self.selected_block_id = id;
        self.folders.block = true;
        self.sync_inputs_from_selection(window, cx);
        if self.config.show_right_inspector {
            cx.notify();
        } else {
            self.toggle_inspector(cx);
        }
    }

    pub fn add_block(
        &mut self,
        kind: labelapp_core::BlockKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = self.design.add_block(kind);
        self.select_block(id, window, cx);
        self.recompute_batch_and_preview(window, cx);
    }

    pub fn move_block(
        &mut self,
        index: usize,
        delta: isize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let target = index as isize + delta;
        if target < 0 || target as usize >= self.design.blocks.len() {
            return;
        }
        self.design.blocks.swap(index, target as usize);
        self.recompute_batch_and_preview(window, cx);
    }

    pub fn toggle_block_enabled(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(blk) = self.design.blocks.iter_mut().find(|b| b.id == id) {
            blk.enabled = !blk.enabled;
            self.recompute_batch_and_preview(window, cx);
        }
    }

    pub fn remove_block(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        if self.design.blocks.len() <= 1 {
            return;
        }
        self.design.blocks.retain(|b| b.id != id);
        if self.selected_block_id == id {
            self.selected_block_id = self.design.blocks.first().map(|b| b.id).unwrap_or(0);
            self.sync_inputs_from_selection(window, cx);
        }
        self.recompute_batch_and_preview(window, cx);
    }

    pub fn mutate_design(
        &mut self,
        f: impl FnOnce(&mut LabelDesign),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        f(&mut self.design);
        self.recompute_batch_and_preview(window, cx);
    }

    pub fn update_selected_text(
        &mut self,
        f: impl FnOnce(TextPatch<'_>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(blk) = self.selected_block_mut()
            && let labelapp_core::BlockKind::Text {
                font_family,
                font_size_px,
                align,
                vertical_margin_px,
                center_vertically,
                invert,
                ..
            } = &mut blk.kind
        {
            f(TextPatch {
                font_family,
                font_size_px,
                align,
                vertical_margin_px,
                center_vertically,
                invert,
            });
        }
        self.recompute_batch_and_preview(window, cx);
    }

    pub fn update_selected_qr(
        &mut self,
        ec: impl FnOnce(&mut QrEcLevel),
        quiet_zone: Option<u8>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(blk) = self.selected_block_mut()
            && let labelapp_core::BlockKind::QrCode {
                ec_level,
                quiet_zone: qz,
                ..
            } = &mut blk.kind
        {
            ec(ec_level);
            if let Some(next_qz) = quiet_zone {
                *qz = next_qz;
            }
        }
        self.recompute_batch_and_preview(window, cx);
    }

    pub fn update_selected_barcode(
        &mut self,
        sym: Option<BarcodeSymbology>,
        mod_w: Option<u8>,
        show_text: Option<bool>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(blk) = self.selected_block_mut()
            && let labelapp_core::BlockKind::Barcode {
                symbology,
                module_width_px,
                show_text: st,
                ..
            } = &mut blk.kind
        {
            if let Some(s) = sym {
                *symbology = s;
            }
            if let Some(w) = mod_w {
                *module_width_px = w;
            }
            if let Some(v) = show_text {
                *st = v;
            }
        }
        self.recompute_batch_and_preview(window, cx);
    }

    pub fn update_selected_image(
        &mut self,
        binarize: Option<ImageBinarize>,
        auto_invert: Option<bool>,
        scale_pct: Option<u8>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(blk) = self.selected_block_mut()
            && let labelapp_core::BlockKind::Image {
                binarize: b,
                auto_invert: ai,
                scale_pct: sp,
                ..
            } = &mut blk.kind
        {
            if let Some(v) = binarize {
                *b = v;
            }
            if let Some(v) = auto_invert {
                *ai = v;
            }
            if let Some(v) = scale_pct {
                *sp = v;
            }
        }
        self.recompute_batch_and_preview(window, cx);
    }

    pub fn update_selected_spacer(
        &mut self,
        width_mm: Option<f32>,
        cut_mark: Option<bool>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(blk) = self.selected_block_mut()
            && let labelapp_core::BlockKind::Spacer {
                width_mm: wm,
                cut_mark: cm,
            } = &mut blk.kind
        {
            if let Some(v) = width_mm {
                *wm = v;
            }
            if let Some(v) = cut_mark {
                *cm = v;
            }
        }
        self.recompute_batch_and_preview(window, cx);
    }

    pub fn pick_image_for_selected_block(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picked = rfd::FileDialog::new()
            .add_filter("Images", &["png", "jpg", "jpeg", "webp", "svg", "svgz"])
            .pick_file();
        if let Some(path) = picked {
            if let Some(blk) = self.selected_block_mut()
                && let labelapp_core::BlockKind::Image { path: slot, .. } = &mut blk.kind
            {
                *slot = Some(path);
            }
            self.recompute_batch_and_preview(window, cx);
        }
    }

    pub fn set_batch_mode(&mut self, mode: BatchMode, window: &mut Window, cx: &mut Context<Self>) {
        self.batch.mode = mode;
        if let BatchMode::List { items } = &self.batch.mode {
            self.syncing_inputs = true;
            self.batch_list_state.update(cx, |state, cx| {
                state.set_value(items.clone(), window, cx);
            });
            self.syncing_inputs = false;
        }
        self.batch_preview_index = 0;
        self.recompute_batch_and_preview(window, cx);
    }

    pub fn update_sequence(
        &mut self,
        f: impl FnOnce(&mut i32, &mut i32, &mut u32, &mut u8),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let BatchMode::Sequence {
            start,
            end,
            step,
            zero_pad,
        } = &mut self.batch.mode
        {
            f(start, end, step, zero_pad);
            self.recompute_batch_and_preview(window, cx);
        }
    }

    fn on_text_input_changed(
        &mut self,
        value: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(blk) = self.selected_block_mut()
            && let labelapp_core::BlockKind::Text { content, .. } = &mut blk.kind
        {
            *content = value;
        }
        self.recompute_batch_and_preview(window, cx);
    }

    fn on_code_input_changed(
        &mut self,
        value: String,
        edit_caption: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(
            labelapp_core::BlockKind::QrCode { data, caption, .. }
            | labelapp_core::BlockKind::Barcode { data, caption, .. },
        ) = self.selected_block_mut().map(|block| &mut block.kind)
        else {
            return;
        };
        let field = if edit_caption { caption } else { data };
        *field = value;
        self.recompute_batch_and_preview(window, cx);
    }

    fn on_batch_list_changed(
        &mut self,
        value: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let BatchMode::List { items } = &mut self.batch.mode {
            *items = value;
            self.recompute_batch_and_preview(window, cx);
        }
    }

    fn sync_inputs_from_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(blk) = self.selected_block().cloned() else {
            return;
        };
        self.syncing_inputs = true;
        match blk.kind {
            labelapp_core::BlockKind::Text { content, .. } => {
                self.text_area_state.update(cx, |state, cx| {
                    state.set_value(placeholder_content(content), window, cx);
                });
            }
            labelapp_core::BlockKind::QrCode { data, caption, .. }
            | labelapp_core::BlockKind::Barcode { data, caption, .. } => {
                self.code_value_state.update(cx, |state, cx| {
                    state.set_value(placeholder_content(data), window, cx);
                });
                self.code_caption_state.update(cx, |state, cx| {
                    state.set_value(placeholder_content(caption), window, cx);
                });
            }
            _ => {}
        }
        self.syncing_inputs = false;
    }

    pub fn push_log(&mut self, message: impl Into<String>) {
        let ts = chrono::Local::now().format("%H:%M:%S");
        self.printer_logs.push(format!("[{ts}] {}", message.into()));
        if self.printer_logs.len() > 40 {
            let drain = self.printer_logs.len() - 40;
            self.printer_logs.drain(0..drain);
        }
    }

    fn recompute_batch_and_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.batch.expand(&self.design) {
            Ok(labels) => {
                self.batch_labels = labels;
                self.batch_error = None;
                if self.batch_preview_index >= self.batch_labels.len() {
                    self.batch_preview_index = self.batch_labels.len().saturating_sub(1);
                }
            }
            Err(err) => {
                self.batch_error = Some(err.to_string());
                self.batch_labels = vec![self.design.clone()];
                self.batch_preview_index = 0;
            }
        }
        self.rebuild_preview(window, cx);
        self.rebuild_batch_filmstrip();
    }

    fn rebuild_batch_filmstrip(&mut self) {
        if self.batch_labels.len() <= 1 || self.batch_error.is_some() {
            self.batch_filmstrip_items.clear();
            return;
        }
        let device = self.active_device_info();
        let fallback_len = self.rendered.length_mm;
        let palette = tape_palette(self.design.tape);
        let max_render = 24usize;
        self.batch_filmstrip_items = self
            .batch_labels
            .iter()
            .enumerate()
            .map(|(idx, lbl)| {
                let length_mm = if idx < max_render {
                    self.renderer
                        .render(lbl, &device)
                        .map(|r| r.length_mm)
                        .unwrap_or(fallback_len)
                } else {
                    fallback_len
                };
                BatchFilmstripItem {
                    index: idx,
                    label: lbl.summary(),
                    length_mm,
                    tape_rgb: palette.tape_rgb,
                    ink_rgb: palette.ink_rgb,
                    is_clear: palette.is_clear,
                }
            })
            .collect();
    }

    pub fn rebuild_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let preview_design = self
            .batch_labels
            .get(self.batch_preview_index)
            .unwrap_or(&self.design);
        let device = self.active_device_info();
        if let Ok(rendered) = self.renderer.render(preview_design, &device) {
            let composite = composite_tape_preview(&rendered, preview_design.tape, self.pixel_grid);
            if let Some(old) = self.preview_image.take() {
                let _ = window.drop_image(old);
            }
            if let Some(buf) = image::ImageBuffer::<image::Rgba<u8>, Vec<u8>>::from_raw(
                composite.width,
                composite.height,
                composite.bgra,
            ) {
                let frame = image::Frame::new(buf);
                self.preview_image = Some(Arc::new(RenderImage::new(smallvec::smallvec![frame])));
            }
            let next_len = rendered.length_mm;
            let changed_len = self
                .strip_width_history
                .last()
                .is_none_or(|prev| (prev - next_len).abs() >= 0.05);
            if changed_len {
                self.strip_width_history.push(next_len);
                if self.strip_width_history.len() > 24 {
                    let drain = self.strip_width_history.len() - 24;
                    self.strip_width_history.drain(0..drain);
                }
                self.push_log(format!(
                    "Rasterize {next_len:.1}mm ({}×{}px)",
                    rendered.bitmap.width(),
                    rendered.printable_px
                ));
            }
            self.rendered = rendered;
        }
        cx.notify();
    }

    pub fn set_tape_width(&mut self, width_mm: u8, window: &mut Window, cx: &mut Context<Self>) {
        if self.printer.is_some() {
            return;
        }
        self.design.tape.width_mm = width_mm;
        self.config.offline_tape.width_mm = width_mm;
        let _ = self.store.save_config(&self.config);
        self.recompute_batch_and_preview(window, cx);
    }

    pub fn set_tape_preset(&mut self, spec: TapeSpec, window: &mut Window, cx: &mut Context<Self>) {
        if self.printer.is_some() {
            return;
        }
        self.design.tape = spec;
        self.config.offline_tape = spec;
        let _ = self.store.save_config(&self.config);
        self.recompute_batch_and_preview(window, cx);
    }

    pub fn refresh_printer(&mut self, cx: &mut Context<Self>) {
        self.status_message = "Refreshing USB…".to_string();
        self.push_log("Scanning USB bus…");
        self.printer_service.refresh();
        cx.notify();
    }

    pub fn feed_and_cut(&mut self, cx: &mut Context<Self>) {
        self.status_message = "Feeding & cutting tape…".to_string();
        self.push_log("Feed & cut requested");
        self.printer_service.feed_and_cut();
        cx.notify();
    }

    pub fn print_or_cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(pending) = &self.pending_print {
            pending.cancellation.cancel();
            self.status_message = "Cancelling print job…".to_string();
            cx.notify();
            return;
        }

        let Some(printer) = self.printer.as_ref() else {
            window.push_notification(
                Notification::new()
                    .title("No USB Printer")
                    .message("Connect your PT-E720BT over USB and power it on to print.")
                    .with_type(NotificationType::Warning),
                cx,
            );
            return;
        };
        if printer.status.is_none() {
            let message = printer
                .error_message
                .clone()
                .unwrap_or_else(|| "No status returned by printer".to_string());
            self.show_printer_error(message, window, cx);
            return;
        }
        if !printer
            .loaded_tape()
            .is_some_and(|tape| tape.media_width == self.design.tape.width_mm)
        {
            window.push_notification(
                Notification::new()
                    .title("Cassette Not Ready")
                    .message(
                        "Load the matching tape cassette, then refresh the printer and try again.",
                    )
                    .with_type(NotificationType::Warning),
                cx,
            );
            return;
        }

        if let Some(err) = &self.batch_error {
            window.push_notification(
                Notification::new()
                    .title("Invalid Batch")
                    .message(err.clone())
                    .with_type(NotificationType::Error),
                cx,
            );
            return;
        }

        let device = printer.device_info();
        let jobs = match self.renderer.render_print_jobs(
            &self.batch_labels,
            &device,
            self.design.print.copies,
        ) {
            Ok(jobs) => jobs,
            Err(err) => {
                window.push_notification(
                    Notification::new()
                        .title("Cannot Print Label")
                        .message(err.to_string())
                        .with_type(NotificationType::Error),
                    cx,
                );
                return;
            }
        };

        let total = jobs.len();
        let target = PrintTarget {
            vid: printer.vid,
            pid: printer.pid,
            media_width_mm: self.design.tape.width_mm,
        };
        match self.printer_service.print_jobs(
            jobs,
            self.design.print.chain_print,
            self.design.print.precut,
            target,
        ) {
            Ok(cancellation) => {
                self.pending_print = Some(PendingPrint::new(
                    &self.design,
                    &printer.model_name,
                    cancellation,
                ));
                self.status_message = format!("Queued {total} label(s)…");
                self.push_log(format!("Queued {total} label(s) to {}", printer.model_name));
                cx.notify();
            }
            Err(err) => self.show_printer_error(err, window, cx),
        }
    }

    fn handle_printer_event(
        &mut self,
        evt: PrinterEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match evt {
            PrinterEvent::Disconnected => {
                self.printer = None;
                self.design.tape = self.config.offline_tape;
                if !self.is_printing() {
                    self.status_message = "USB disconnected · Simulator mode".to_string();
                }
                self.push_log("USB disconnected · Simulator mode");
                self.recompute_batch_and_preview(window, cx);
            }
            PrinterEvent::Connected(snap) => {
                let loaded_tape = snap.loaded_tape();
                if let Some(tape) = loaded_tape {
                    self.design.tape = TapeSpec {
                        width_mm: tape.media_width,
                        tape_color: tape.tape_color,
                        text_color: tape.text_color,
                    };
                }
                if !self.is_printing() {
                    self.status_message = if let Some(err) = &snap.error_message {
                        format!("{} warning: {err}", snap.model_name)
                    } else if let Some(tape) = loaded_tape {
                        format!(
                            "{} ready ({}mm {})",
                            snap.model_name,
                            tape.media_width,
                            tape.tape_color_name()
                        )
                    } else {
                        format!("{} · No tape loaded", snap.model_name)
                    };
                }
                self.push_log(format!("USB {} connected", snap.model_name));
                self.printer = Some(snap);
                self.recompute_batch_and_preview(window, cx);
            }
            PrinterEvent::PrintProgress { current, total } => {
                if self
                    .pending_print
                    .as_ref()
                    .is_some_and(|pending| !pending.cancellation.is_cancelled())
                {
                    self.status_message = format!("Printing {current} / {total}…");
                    cx.notify();
                }
            }
            PrinterEvent::PrintFinished {
                printed,
                unconfirmed,
            } => {
                let Some(pending) = self.pending_print.take() else {
                    return;
                };
                if let Ok(next_hist) =
                    self.store
                        .record_history(&pending.design, &pending.printer_name, printed)
                {
                    self.history = next_hist;
                }
                let msg = if unconfirmed {
                    format!("Sent {printed} label(s) (status unconfirmed).")
                } else {
                    format!("Printed {printed} label(s).")
                };
                self.status_message = msg.clone();
                self.push_log(msg.clone());
                window.push_notification(
                    Notification::new()
                        .title("Print Complete")
                        .message(msg)
                        .with_type(NotificationType::Success),
                    cx,
                );
                cx.notify();
            }
            PrinterEvent::PrintFailed(err) => {
                self.pending_print = None;
                self.show_printer_error(err, window, cx);
            }
            PrinterEvent::FeedCutFinished => {
                if !self.is_printing() {
                    self.status_message = "Feed & cut completed".to_string();
                }
                window.push_notification(
                    Notification::new()
                        .title("Feed & Cut")
                        .message("Tape fed and cut.")
                        .with_type(NotificationType::Info),
                    cx,
                );
                cx.notify();
            }
            PrinterEvent::Error(err) => self.show_printer_error(err, window, cx),
        }
    }

    fn show_printer_error(&mut self, err: String, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_printing() {
            self.status_message = err.clone();
        }
        window.push_notification(
            Notification::new()
                .title("Printer Error")
                .message(err)
                .with_type(NotificationType::Error),
            cx,
        );
        cx.notify();
    }

    pub fn open_save_template_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if window.has_active_dialog(cx) {
            return;
        }
        let name_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(self.design.name.clone())
                .placeholder("Template name...")
        });
        let initial_focus = Cell::new(true);
        let view_entity = cx.entity().clone();

        window.open_dialog(cx, move |dialog, window, cx| {
            if initial_focus.replace(false) {
                name_input.focus_handle(cx).focus(window, cx);
            }
            let input_for_ok = name_input.clone();
            let view_for_ok = view_entity.clone();

            dialog
                .title("Save Label Template")
                .child(
                    v_flex()
                        .gap_2()
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(
                                    "Save the current strip layout as a reusable TOML template.",
                                ),
                        )
                        .child(Input::new(&name_input)),
                )
                .on_ok(move |_, window, cx| {
                    let next_name = input_for_ok.read(cx).value().trim().to_string();
                    view_for_ok.update(cx, |this, cx| {
                        if !next_name.is_empty() {
                            this.design.name = next_name;
                            this.sync_window_title(window);
                        }
                        match this.store.save_template(&this.design) {
                            Ok(saved) => {
                                this.templates = this.store.list_templates().unwrap_or_default();
                                window.push_notification(
                                    Notification::new()
                                        .title("Template Saved")
                                        .message(format!("Saved '{}'", saved.name))
                                        .with_type(NotificationType::Success),
                                    cx,
                                );
                            }
                            Err(e) => {
                                window.push_notification(
                                    Notification::new()
                                        .title("Save Failed")
                                        .message(e.to_string())
                                        .with_type(NotificationType::Error),
                                    cx,
                                );
                            }
                        }
                        cx.notify();
                    });
                    true
                })
        });
    }

    pub fn load_template(&mut self, slug: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Ok(loaded) = self.store.load_template(slug) {
            self.restore_design(loaded, window, cx);
        }
    }

    pub fn delete_template(&mut self, slug: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.store.delete_template(slug).is_ok() {
            self.templates = self.store.list_templates().unwrap_or_default();
            window.push_notification(
                Notification::new()
                    .title("Template Removed")
                    .message(format!("Deleted '{slug}'"))
                    .with_type(NotificationType::Info),
                cx,
            );
            cx.notify();
        }
    }

    pub fn restore_design(
        &mut self,
        mut design: LabelDesign,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(tape) = self.printer.as_ref().and_then(PrinterSnapshot::loaded_tape) {
            design.tape = TapeSpec {
                width_mm: tape.media_width,
                tape_color: tape.tape_color,
                text_color: tape.text_color,
            };
        }
        self.selected_block_id = design.blocks.first().map(|b| b.id).unwrap_or(1);
        self.design = design;
        self.sync_window_title(window);
        self.sync_inputs_from_selection(window, cx);
        self.recompute_batch_and_preview(window, cx);
    }

    pub fn menu_state(&self) -> crate::menu::MenuState {
        crate::menu::MenuState {
            show_left_sidebar: self.config.show_left_sidebar,
            show_right_inspector: self.config.show_right_inspector,
            show_batch: self.config.show_right_inspector && self.folders.batch_mode,
            zoom: self.zoom,
            pixel_grid: self.pixel_grid,
        }
    }

    pub(crate) fn sync_menus(&self, cx: &App) {
        crate::menu::sync_menus(self.menu_state(), cx);
    }

    fn sync_window_title(&self, window: &mut Window) {
        window.set_window_title(&format!("{} — LabelApp", self.design.name));
    }

    pub fn new_design(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.restore_design(LabelDesign::default(), window, cx);
    }

    pub fn open_template_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if window.has_active_dialog(cx) {
            return;
        }
        let picked = rfd::FileDialog::new()
            .add_filter("Label Template (TOML)", &["toml"])
            .set_directory(self.store.templates_dir())
            .pick_file();
        let Some(path) = picked else {
            return;
        };
        match LocalStore::load_template_path(&path) {
            Ok(design) => self.restore_design(design, window, cx),
            Err(err) => {
                window.push_notification(
                    Notification::new()
                        .title("Open Template Failed")
                        .message(err.to_string())
                        .with_type(NotificationType::Error),
                    cx,
                );
            }
        }
    }

    pub fn export_preview_png(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if window.has_active_dialog(cx) {
            return;
        }
        let preview_design = self
            .batch_labels
            .get(self.batch_preview_index)
            .unwrap_or(&self.design);
        let default_name = preview_design.name.trim().replace('/', "-");
        let file_name = if default_name.is_empty() {
            "label.png".to_string()
        } else {
            format!("{default_name}.png")
        };
        let Some(path) = rfd::FileDialog::new()
            .add_filter("PNG Image", &["png"])
            .set_file_name(file_name)
            .save_file()
        else {
            return;
        };

        let composite = composite_tape_preview(&self.rendered, preview_design.tape, false);
        let mut rgba = composite.bgra;
        for pixel in rgba.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        let result = image::RgbaImage::from_raw(composite.width, composite.height, rgba)
            .ok_or_else(|| "Invalid preview buffer dimensions".to_string())
            .and_then(|img| img.save(&path).map_err(|err| err.to_string()));

        match result {
            Ok(()) => {
                window.push_notification(
                    Notification::new()
                        .title("Exported PNG")
                        .message(format!("Saved {}", path.display()))
                        .with_type(NotificationType::Success),
                    cx,
                );
            }
            Err(err) => {
                window.push_notification(
                    Notification::new()
                        .title("Export Failed")
                        .message(err)
                        .with_type(NotificationType::Error),
                    cx,
                );
            }
        }
    }

    pub fn open_about_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if window.has_active_dialog(cx) {
            return;
        }
        window.open_alert_dialog(cx, |dialog, _, cx| {
            let theme = cx.theme();
            dialog
                .title("About LabelApp")
                .description(format!(
                    "LabelApp v{}\nBrother P-Touch label designer and USB print utility.\nLicense: GPL-3.0-or-later",
                    env!("CARGO_PKG_VERSION")
                ))
                .close_button(true)
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child("Supports Brother P-Touch USB tape printers including PT-E720BT."),
                )
        });
    }

    pub fn open_shortcuts_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if window.has_active_dialog(cx) {
            return;
        }
        const SHORTCUTS: &[(&str, &str)] = &[
            ("⌘N", "New Label"),
            ("⌘O", "Open Template…"),
            ("⇧⌘L", "Browse Library"),
            ("⌘S", "Save Template…"),
            ("⌘E", "Export PNG…"),
            ("⌘P / ⌘⏎", "Print / Cancel Print"),
            ("⌘R", "Refresh USB Printer"),
            ("⌘K", "Feed & Cut Tape"),
            ("⌘\\", "Toggle Left Sidebar"),
            ("⇧⌘\\", "Toggle Right Sidebar"),
            ("⌘B", "Toggle Batch Panel"),
            ("⌘0 / ⌘1 / ⌘2 / ⌘3", "Preview Zoom (Fit / 1× / 2× / 3×)"),
            ("⌘'", "Toggle Pixel Grid"),
            ("⌃⌘F", "Toggle Full Screen"),
            ("⌘W / ⌘M / ⌘H / ⌘Q", "Close / Minimize / Hide / Quit"),
        ];
        window.open_alert_dialog(cx, |dialog, _, cx| {
            let theme = cx.theme().clone();
            dialog
                .title("Keyboard Shortcuts")
                .width(px(460.))
                .close_button(true)
                .child(v_flex().gap_1().children(SHORTCUTS.iter().map(|(keys, desc)| {
                    h_flex()
                        .justify_between()
                        .items_center()
                        .py_0p5()
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.foreground)
                                .child(*desc),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_family(theme.mono_font_family.clone())
                                .text_color(theme.muted_foreground)
                                .child(*keys),
                        )
                })))
        });
    }

    fn show_library(&mut self, cx: &mut Context<Self>) {
        self.sidebar_tab = SidebarTab::Library;
        if !self.config.show_left_sidebar {
            self.config.show_left_sidebar = true;
            let _ = self.store.save_config(&self.config);
        }
        self.sync_menus(cx);
        cx.notify();
    }

    fn set_zoom(&mut self, zoom: PreviewZoom, cx: &mut Context<Self>) {
        self.zoom = zoom;
        self.sync_menus(cx);
        cx.notify();
    }

    fn toggle_pixel_grid(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.pixel_grid = !self.pixel_grid;
        self.sync_menus(cx);
        self.rebuild_preview(window, cx);
    }

    fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.config.show_left_sidebar = !self.config.show_left_sidebar;
        let _ = self.store.save_config(&self.config);
        self.sync_menus(cx);
        cx.notify();
    }

    fn toggle_batch(&mut self, cx: &mut Context<Self>) {
        self.folders.batch_mode = !self.folders.batch_mode;
        if self.folders.batch_mode && !self.config.show_right_inspector {
            self.config.show_right_inspector = true;
            let _ = self.store.save_config(&self.config);
        }
        self.sync_menus(cx);
        cx.notify();
    }

    fn toggle_inspector(&mut self, cx: &mut Context<Self>) {
        self.config.show_right_inspector = !self.config.show_right_inspector;
        let _ = self.store.save_config(&self.config);
        self.sync_menus(cx);
        cx.notify();
    }
}

impl Render for LabelAppView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if window.focused(cx).is_none() {
            self.focus_handle.focus(window, cx);
        }
        let theme = cx.theme().clone();
        let tokens = AppTokens::from_theme(&theme);
        let printing = self.is_printing();

        let batch_total = self.batch_labels.len();
        let batch_index = self.batch_preview_index;

        let preview_controls = h_flex()
            .flex_shrink_0()
            .gap(px(8.))
            .items_center()
            .child(
                div()
                    .text_size(px(10.5))
                    .font_family(tokens.mono_font.clone())
                    .text_color(tokens.muted)
                    .child(format!(
                        "{:.1} × {} mm",
                        self.rendered.length_mm, self.design.tape.width_mm
                    )),
            )
            .child(div().w(px(1.)).h(px(14.)).bg(tokens.border))
            .when(batch_total > 1, |this| {
                let prev_ok = batch_index > 0;
                let next_ok = batch_index + 1 < batch_total;
                this.child(
                    h_flex()
                        .gap(px(4.))
                        .items_center()
                        .child(
                            div()
                                .id("tb-batch-prev")
                                .w(px(18.))
                                .h(px(22.))
                                .rounded(px(4.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(11.))
                                .text_color(if prev_ok {
                                    tokens.text
                                } else {
                                    tokens.muted.alpha(0.35)
                                })
                                .when(prev_ok, |this| {
                                    this.cursor_pointer()
                                        .hover(|s| s.bg(tokens.control_bg))
                                        .on_mouse_down(MouseButton::Left, |_, window, _| {
                                            window.prevent_default();
                                        })
                                        .on_click(cx.listener(|this, _, w, cx| {
                                            this.batch_preview_index =
                                                this.batch_preview_index.saturating_sub(1);
                                            this.rebuild_preview(w, cx);
                                        }))
                                })
                                .child(IconName::ChevronLeft),
                        )
                        .child(
                            div()
                                .text_size(px(10.))
                                .font_family(tokens.mono_font.clone())
                                .text_color(tokens.text)
                                .child(format!("{} / {}", batch_index + 1, batch_total)),
                        )
                        .child(
                            div()
                                .id("tb-batch-next")
                                .w(px(18.))
                                .h(px(22.))
                                .rounded(px(4.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(11.))
                                .text_color(if next_ok {
                                    tokens.text
                                } else {
                                    tokens.muted.alpha(0.35)
                                })
                                .when(next_ok, |this| {
                                    this.cursor_pointer()
                                        .hover(|s| s.bg(tokens.control_bg))
                                        .on_mouse_down(MouseButton::Left, |_, window, _| {
                                            window.prevent_default();
                                        })
                                        .on_click(cx.listener(|this, _, w, cx| {
                                            if this.batch_preview_index + 1
                                                < this.batch_labels.len()
                                            {
                                                this.batch_preview_index += 1;
                                                this.rebuild_preview(w, cx);
                                            }
                                        }))
                                })
                                .child(IconName::ChevronRight),
                        ),
                )
            })
            .child(
                h_flex()
                    .gap(px(2.))
                    .items_center()
                    .children(
                        [
                            PreviewZoom::Fit,
                            PreviewZoom::Scale100,
                            PreviewZoom::Scale200,
                            PreviewZoom::Scale300,
                        ]
                        .into_iter()
                        .enumerate()
                        .map(|(i, z)| {
                            let active = self.zoom == z;
                            div()
                                .id(("tb-zoom", i))
                                .w(px(30.))
                                .h(px(22.))
                                .rounded(px(4.))
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(10.))
                                .font_weight(if active {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::MEDIUM
                                })
                                .when(active, |this| {
                                    this.bg(tokens.accent).text_color(tokens.accent_fg)
                                })
                                .when(!active, |this| {
                                    this.text_color(tokens.muted)
                                        .hover(|s| s.bg(tokens.control_bg).text_color(tokens.text))
                                })
                                .on_mouse_down(MouseButton::Left, |_, window, _| {
                                    window.prevent_default();
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.set_zoom(z, cx);
                                }))
                                .child(z.label())
                        }),
                    )
                    .child(
                        div()
                            .id("tb-toggle-pixel-grid")
                            .ml(px(4.))
                            .w(px(24.))
                            .h(px(22.))
                            .rounded(px(4.))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(11.))
                            .when(self.pixel_grid, |this| {
                                this.bg(tokens.accent).text_color(tokens.accent_fg)
                            })
                            .when(!self.pixel_grid, |this| {
                                this.bg(tokens.control_bg)
                                    .border_1()
                                    .border_color(tokens.border)
                                    .text_color(tokens.muted)
                                    .hover(|s| s.text_color(tokens.text))
                            })
                            .tooltip(|w, cx| {
                                gpui_kit::component::tooltip::Tooltip::new(
                                    "Toggle 180 DPI Pixel Grid (⌘')",
                                )
                                .build(w, cx)
                            })
                            .on_mouse_down(MouseButton::Left, |_, window, _| {
                                window.prevent_default();
                            })
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.toggle_pixel_grid(w, cx);
                            }))
                            .child(IconName::Grid2x2),
                    ),
            );

        let titlebar = TitleBar::new().h(px(38.)).child(
            h_flex()
                .w_full()
                .pr(px(10.))
                .gap(px(10.))
                .justify_between()
                .items_center()
                .child(
                    h_flex()
                        .min_w_0()
                        .gap(px(10.))
                        .items_center()
                        .child(
                            Button::new("tb-left-pane")
                                .secondary()
                                .small()
                                .w(px(26.))
                                .h(px(24.))
                                .rounded(px(4.))
                                .bg(tokens.control_bg)
                                .border_1()
                                .border_color(tokens.border)
                                .icon(IconName::PanelLeft)
                                .tooltip("Toggle Left Sidebar (⌘\\)")
                                .on_click(cx.listener(|this, _, _, cx| this.toggle_sidebar(cx))),
                        )
                        .child(div().w(px(1.)).h(px(16.)).bg(tokens.border))
                        .child(
                            div()
                                .min_w_0()
                                .text_size(px(13.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(tokens.text)
                                .truncate()
                                .child(self.design.name.clone()),
                        )
                        .child(PrinterStatusPill::new(
                            self.printer.clone(),
                            self.design.tape,
                            cx.listener_fn(|this, width, w, cx| {
                                this.set_tape_width(width, w, cx);
                            }),
                            cx.listener_fn(|this, spec, w, cx| {
                                this.set_tape_preset(spec, w, cx);
                            }),
                            cx.listener_fn0(|this, _, cx| {
                                this.refresh_printer(cx);
                            }),
                        )),
                )
                .child(preview_controls)
                .child(
                    h_flex()
                        .flex_shrink_0()
                        .gap(px(8.))
                        .items_center()
                        .child(
                            Button::new("tb-save")
                                .secondary()
                                .small()
                                .h(px(24.))
                                .px(px(12.))
                                .rounded(px(5.))
                                .bg(tokens.control_bg)
                                .border_1()
                                .border_color(tokens.border)
                                .label("Save")
                                .tooltip("Save Template (⌘S)")
                                .on_click(cx.listener(|this, _, w, cx| {
                                    this.open_save_template_dialog(w, cx);
                                })),
                        )
                        .child({
                            let mut btn = Button::new("tb-print")
                                .small()
                                .h(px(24.))
                                .px(px(12.))
                                .rounded(px(5.))
                                .icon(if printing {
                                    IconName::Square
                                } else {
                                    IconName::Printer
                                })
                                .label(if printing { "Cancel" } else { "Print" })
                                .tooltip("Print Label (⌘⏎)")
                                .on_click(cx.listener(|this, _, w, cx| {
                                    this.print_or_cancel(w, cx);
                                }));
                            if printing {
                                btn = btn.danger();
                            } else {
                                btn = btn.primary();
                            }
                            btn
                        })
                        .child(div().w(px(1.)).h(px(16.)).bg(tokens.border))
                        .child(
                            Button::new("tb-right-pane")
                                .secondary()
                                .small()
                                .w(px(26.))
                                .h(px(24.))
                                .rounded(px(4.))
                                .bg(tokens.control_bg)
                                .border_1()
                                .border_color(tokens.border)
                                .icon(IconName::PanelRight)
                                .tooltip("Toggle Right Sidebar (⌘⇧\\)")
                                .on_click(cx.listener(|this, _, _, cx| this.toggle_inspector(cx))),
                        ),
                ),
        );

        let filmstrip = if !self.batch_filmstrip_items.is_empty() {
            let title = match &self.batch.mode {
                BatchMode::Sequence { start, end, .. } => {
                    format!("BATCH SEQUENCE · n = {start}..{end}")
                }
                BatchMode::List { .. } => {
                    format!("BATCH LIST · {} items", self.batch_filmstrip_items.len())
                }
                BatchMode::Single => "BATCH".to_string(),
            };
            let count_label = format!("{} labels queued", self.batch_filmstrip_items.len());
            Some(BatchFilmstrip::new(
                title,
                count_label,
                self.batch_filmstrip_items.clone(),
                self.batch_preview_index,
                cx.listener_fn(|this, idx, w, cx| {
                    this.batch_preview_index = idx;
                    this.rebuild_preview(w, cx);
                }),
            ))
        } else {
            None
        };

        let preview = TapePreviewCanvas::new(
            self.preview_image.clone(),
            self.rendered.bitmap.width(),
            self.rendered.bitmap.height(),
            self.rendered.printable_px,
            self.rendered.dpi,
            self.rendered.length_mm,
            self.zoom,
            self.rendered.warnings.clone(),
        )
        .filmstrip(filmstrip);

        let split_bounds_prepaint = self.main_split_bounds.clone();
        let split_bounds_drag = self.main_split_bounds.clone();

        let mut main_split = h_flex()
            .id("main-split")
            .size_full()
            .on_prepaint(move |bounds, _, _| {
                split_bounds_prepaint.set(bounds);
            })
            .on_drag_move::<DragSidebar>(cx.listener(
                move |this, event: &DragMoveEvent<DragSidebar>, _, cx| {
                    let bounds = split_bounds_drag.get();
                    if f32::from(bounds.size.width) <= 1.0 {
                        return;
                    }
                    match event.drag(cx) {
                        DragSidebar::Left => {
                            let next = (event.event.position.x - bounds.origin.x)
                                .clamp(px(200.), px(360.));
                            if this.left_sidebar_width != next {
                                this.left_sidebar_width = next;
                                cx.notify();
                            }
                        }
                        DragSidebar::Right => {
                            let next = (bounds.right() - event.event.position.x)
                                .clamp(px(240.), px(380.));
                            if this.right_sidebar_width != next {
                                this.right_sidebar_width = next;
                                cx.notify();
                            }
                        }
                    }
                },
            ));

        if self.config.show_left_sidebar {
            main_split = main_split.child(
                div()
                    .w(self.left_sidebar_width)
                    .h_full()
                    .flex_shrink_0()
                    .relative()
                    .child(render_sidebar(self, cx))
                    .child(
                        resize_handle("left-sidebar-resize", Axis::Horizontal)
                            .inside(HandleEdge::Trailing)
                            .on_drag(DragSidebar::Left, |drag, _, _, cx| {
                                cx.stop_propagation();
                                cx.new(|_| *drag)
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_sidebar(cx);
                            })),
                    ),
            );
        }

        main_split = main_split.child(div().flex_1().min_w_0().h_full().child(preview));

        if self.config.show_right_inspector {
            main_split = main_split.child(
                div()
                    .w(self.right_sidebar_width)
                    .h_full()
                    .flex_shrink_0()
                    .relative()
                    .child(render_right_sidebar(self, cx))
                    .child(
                        resize_handle("right-sidebar-resize", Axis::Horizontal)
                            .inside(HandleEdge::Leading)
                            .on_drag(DragSidebar::Right, |drag, _, _, cx| {
                                cx.stop_propagation();
                                cx.new(|_| *drag)
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_inspector(cx);
                            })),
                    ),
            );
        }

        let sb_dot_color = if let Some(p) = &self.printer {
            if p.error_message.is_some() || p.loaded_tape().is_none() {
                tokens.warning
            } else {
                tokens.success
            }
        } else {
            tokens.muted
        };

        let status_bar = StatusBar::new()
            .h(px(26.))
            .px(px(12.))
            .bg(tokens.panel_bg)
            .border_t_1()
            .border_color(tokens.border)
            .left(
                h_flex()
                    .gap(px(6.))
                    .items_center()
                    .child(div().size(px(6.)).rounded_full().bg(sb_dot_color))
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(tokens.muted)
                            .child(self.status_message.clone()),
                    ),
            )
            .child(
                div()
                    .text_size(px(10.5))
                    .font_family(tokens.mono_font.clone())
                    .text_color(tokens.text)
                    .child(format!(
                        "{:.1} × {} mm  ·  {} × {} px @ {} DPI",
                        self.rendered.length_mm,
                        self.design.tape.width_mm,
                        self.rendered.bitmap.width(),
                        self.rendered.printable_px,
                        self.rendered.dpi
                    )),
            )
            .right(
                div()
                    .text_size(px(10.))
                    .font_family(tokens.mono_font.clone())
                    .text_color(tokens.muted)
                    .child("⌘P Print · ⌘S Save · ⌘B Batch · ⌘R USB"),
            );

        v_flex()
            .size_full()
            .track_focus(&self.focus_handle)
            .bg(theme.background)
            .text_color(theme.foreground)
            .on_action(cx.listener(|this, _: &PrintLabel, w, cx| {
                this.print_or_cancel(w, cx);
            }))
            .on_action(cx.listener(|this, _: &SaveTemplate, w, cx| {
                this.open_save_template_dialog(w, cx);
            }))
            .on_action(cx.listener(|this, _: &ExportPng, w, cx| {
                this.export_preview_png(w, cx);
            }))
            .on_action(cx.listener(|this, _: &RefreshPrinter, _, cx| {
                this.refresh_printer(cx);
            }))
            .on_action(cx.listener(|this, _: &FeedAndCut, _, cx| {
                this.feed_and_cut(cx);
            }))
            .on_action(cx.listener(|this, _: &ShowLibrary, _, cx| {
                this.show_library(cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleBatch, _, cx| {
                this.toggle_batch(cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleSidebar, _, cx| {
                this.toggle_sidebar(cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleInspector, _, cx| {
                this.toggle_inspector(cx);
            }))
            .on_action(cx.listener(|this, _: &ZoomFit, _, cx| {
                this.set_zoom(PreviewZoom::Fit, cx);
            }))
            .on_action(cx.listener(|this, _: &Zoom100, _, cx| {
                this.set_zoom(PreviewZoom::Scale100, cx);
            }))
            .on_action(cx.listener(|this, _: &Zoom200, _, cx| {
                this.set_zoom(PreviewZoom::Scale200, cx);
            }))
            .on_action(cx.listener(|this, _: &Zoom300, _, cx| {
                this.set_zoom(PreviewZoom::Scale300, cx);
            }))
            .on_action(cx.listener(|this, _: &TogglePixelGrid, w, cx| {
                this.toggle_pixel_grid(w, cx);
            }))
            .child(titlebar)
            .child(div().flex_1().min_h_0().child(main_split))
            .child(status_bar)
    }
}

trait ListenerFnExt<V: 'static> {
    fn listener_fn<A, R>(
        &self,
        f: impl Fn(&mut V, A, &mut Window, &mut Context<V>) -> R + 'static,
    ) -> impl Fn(A, &mut Window, &mut App) + 'static;

    fn listener_fn0<R>(
        &self,
        f: impl Fn(&mut V, &mut Window, &mut Context<V>) -> R + 'static,
    ) -> impl Fn(&mut Window, &mut App) + 'static;
}

impl<V: 'static> ListenerFnExt<V> for Context<'_, V> {
    fn listener_fn<A, R>(
        &self,
        f: impl Fn(&mut V, A, &mut Window, &mut Context<V>) -> R + 'static,
    ) -> impl Fn(A, &mut Window, &mut App) + 'static {
        let entity = self.entity().clone();
        move |arg, window, cx| {
            let _ = entity.update(cx, |this, cx| f(this, arg, window, cx));
        }
    }

    fn listener_fn0<R>(
        &self,
        f: impl Fn(&mut V, &mut Window, &mut Context<V>) -> R + 'static,
    ) -> impl Fn(&mut Window, &mut App) + 'static {
        let entity = self.entity().clone();
        move |window, cx| {
            let _ = entity.update(cx, |this, cx| f(this, window, cx));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{PendingPrint, TweakFolders};
    use labelapp_core::LabelDesign;
    use ptouch_core::CancellationToken;

    #[test]
    fn pending_print_keeps_the_submitted_design_when_the_editor_changes() {
        let mut design = LabelDesign::default();
        let submitted = design.clone();
        let pending = PendingPrint::new(&design, "PT-E720BT", CancellationToken::default());

        design.blocks[0].kind = labelapp_core::BlockKind::default_qr();
        design.tape.width_mm = 24;

        assert_ne!(design, submitted);
        assert_eq!(pending.design, submitted);
        assert_eq!(pending.printer_name, "PT-E720BT");
    }

    #[test]
    fn tweak_folders_default_to_block_open_and_rest_collapsed() {
        let folders = TweakFolders::default();
        assert!(folders.block);
        assert!(!folders.margins);
        assert!(!folders.telemetry);
        assert!(!folders.actions);
        assert!(!folders.tape_stock);
        assert!(!folders.print_job);
        assert!(!folders.batch_mode);
    }
}
