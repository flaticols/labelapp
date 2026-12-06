use crate::label_set::{LabelSet, MAX_LABELS};
use crate::palette::open_command_palette;
use crate::placeholders::placeholder_content;
use crate::sidebar::{render_right_sidebar, render_sidebar};
use gpui_kit::assets::IconName;
use gpui_kit::base::ElementExt as _;
use gpui_kit::component::IndexPath;
use gpui_kit::component::button::{Button, ButtonVariant, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState, TextareaState};
use gpui_kit::component::notification::{Notification, NotificationType};
use gpui_kit::component::resizable::{HandleEdge, resize_handle};
use gpui_kit::component::searchable_list::SearchableVec;
use gpui_kit::component::select::{SelectEvent, SelectState};
use gpui_kit::component::status_bar::StatusBar;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, TitleBar, WindowExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use labelapp_components_ui::theme::ui_text_size;
use labelapp_components_ui::{
    AppTokens, BatchFilmstrip, BatchFilmstripItem, HapticPattern, PreviewZoom, PrinterStatusPill,
    TapePreviewCanvas, UpdateNoticeActions, UpdateTitlebarControl, UpdateTitlebarKind,
    perform_haptic, set_haptics_enabled,
};
use labelapp_core::storage::{MAX_UI_FONT_SIZE, MIN_UI_FONT_SIZE};
use labelapp_core::{
    AppConfig, BarcodeSymbology, BatchMode, BatchSpec, BlockKind, BlockTextAlign, HistoryEntry,
    ImageBinarize, LabelBlock, LabelDesign, LocalStore, QrEcLevel, RenderedLabel, StripRenderer,
    TapeSpec, TemplateSummary, composite_tape_preview, default_e720bt_device_info, tape_palette,
};
use labelapp_printer::{PrintTarget, PrinterEvent, PrinterService, PrinterSnapshot};
use labelapp_updater::{UpdateEvent, UpdateRelease, UpdateStatus, UpdaterService};
use ptouch_core::CancellationToken;
use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

gpui_kit::actions!(
    labelapp,
    [
        PrintLabel,
        DuplicateLabel,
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
        ZoomIn,
        ZoomOut,
        TogglePixelGrid,
        OpenCommandPalette,
        PickFont,
        FocusEditor,
        FocusBlocks,
        AddTextBlock,
        AddQrBlock,
        AddBarcodeBlock,
        AddImageBlock,
        AddSpacerBlock,
        SelectPrevBlock,
        SelectNextBlock,
        MoveBlockEarlier,
        MoveBlockLater,
        ToggleBlockEnabled,
        DeleteBlock,
        CycleTextAlign,
        ToggleTextInvert,
        ToggleCenterVertically,
        FontSizeAuto,
        FontSizeLarger,
        FontSizeSmaller,
        PrevBatchLabel,
        NextBatchLabel,
        CycleTapeWidth,
        ToggleHaptics,
    ]
);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarTab {
    Blocks,
    Labels,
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

    pub(crate) label_set: LabelSet,
    pub batch: BatchSpec,
    pub batch_labels: Vec<LabelDesign>,
    pub batch_error: Option<String>,
    pub batch_preview_index: usize,

    pub selected_block_id: u64,
    block_focus_handles: Rc<std::cell::RefCell<HashMap<u64, FocusHandle>>>,
    pub sidebar_tab: SidebarTab,
    pub left_sidebar_width: Pixels,
    pub right_sidebar_width: Pixels,
    main_split_bounds: Rc<Cell<Bounds<Pixels>>>,
    pub folders: TweakFolders,

    pub text_area_state: Entity<TextareaState>,
    pub code_value_state: Entity<InputState>,
    pub code_caption_state: Entity<InputState>,
    pub batch_list_state: Entity<TextareaState>,
    pub font_select_state: Entity<SelectState<SearchableVec<String>>>,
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
    pub updater: UpdaterService,
    pub update_status: UpdateStatus,
    pub status_message: String,

    _subscriptions: Vec<Subscription>,
}

impl LabelAppView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let store = LocalStore::open_default().unwrap_or_else(|_| {
            LocalStore::open_at(std::env::temp_dir().join("labelapp-data"))
                .expect("open fallback store")
        });
        Self::new_with_store(store, PrinterService::spawn(), window, cx)
    }

    pub(crate) fn new_with_store(
        store: LocalStore,
        printer_service: PrinterService,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut config = store.load_config();
        let typography = &mut config.ui_typography;
        typography.font_size = typography
            .font_size
            .clamp(MIN_UI_FONT_SIZE, MAX_UI_FONT_SIZE);
        if typography
            .font_family
            .as_ref()
            .is_some_and(|font| !cx.text_system().all_font_names().contains(font))
        {
            typography.font_family = None;
        }
        crate::settings::apply_typography(typography, cx);
        set_haptics_enabled(config.haptic_feedback);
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
        let mut fonts = ptouch_render::font::list_fonts();
        if fonts.is_empty() {
            fonts = vec!["Helvetica".into(), "Menlo".into(), "Arial".into()];
        }
        let initial_font_ix = design
            .blocks
            .first()
            .and_then(|b| match &b.kind {
                BlockKind::Text { font_family, .. } => {
                    fonts.iter().position(|f| f == font_family)
                }
                _ => None,
            })
            .map(IndexPath::new);
        let font_select_state = cx.new(|cx| {
            SelectState::new(SearchableVec::new(fonts.clone()), initial_font_ix, window, cx)
                .searchable(true)
        });

        let mut renderer = StripRenderer::new();
        let dev = default_e720bt_device_info();
        let rendered = renderer
            .render(&design, &dev)
            .expect("initial strip render");

        let events_rx = printer_service.events_rx.clone();
        let updater = UpdaterService::spawn();
        let update_rx = updater.events_rx.clone();
        let auto_check_updates = config.auto_check_updates;

        let initial_len = rendered.length_mm;
        let initial_w = rendered.bitmap.width();
        let initial_h = rendered.printable_px;
        let initial_dpi = rendered.dpi;

        let mut view = Self {
            focus_handle: cx.focus_handle(),
            store,
            config,
            label_set: LabelSet::new(design),
            batch,
            batch_labels,
            batch_error: None,
            batch_preview_index: 0,

            selected_block_id,
            block_focus_handles: Rc::new(std::cell::RefCell::new(HashMap::new())),
            sidebar_tab: SidebarTab::Blocks,
            left_sidebar_width: px(248.),
            right_sidebar_width: px(280.),
            main_split_bounds: Rc::new(Cell::new(Bounds::default())),
            folders: TweakFolders::default(),
            text_area_state: text_area_state.clone(),
            code_value_state: code_value_state.clone(),
            code_caption_state: code_caption_state.clone(),
            batch_list_state: batch_list_state.clone(),
            font_select_state: font_select_state.clone(),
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
            updater,
            update_status: UpdateStatus::Idle,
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
        let sub_font_select = cx.subscribe_in(
            &font_select_state,
            window,
            |this, _, event: &SelectEvent<SearchableVec<String>>, window, cx| {
                if let SelectEvent::Confirm(Some(chosen)) = event
                    && !this.syncing_inputs
                {
                    let chosen = chosen.clone();
                    perform_haptic(HapticPattern::Alignment);
                    this.update_selected_text(|s| *s.font_family = chosen, window, cx);
                }
            },
        );
        view._subscriptions
            .extend([sub_text, sub_batch, sub_font_select]);

        view.sync_inputs_from_selection(window, cx);
        view.rebuild_preview(window, cx);
        view.focus_primary_editor(window, cx);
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

        // Bridge background updater events onto the GPUI main loop.
        let win_handle_upd = window.window_handle();
        cx.spawn(async move |weak_view, cx| {
            while let Ok(evt) = update_rx.recv().await {
                let res = win_handle_upd.update(cx, |_, window, cx| {
                    let _ = weak_view.update(cx, |this, cx| {
                        this.handle_update_event(evt, window, cx);
                    });
                });
                if res.is_err() {
                    break;
                }
            }
        })
        .detach();

        if auto_check_updates {
            cx.spawn(async move |weak_view, cx| {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(3))
                    .await;
                let _ = weak_view.update(cx, |this, _| {
                    this.updater.check_for_updates(false);
                });
            })
            .detach();
        }

        view
    }

    pub fn is_printing(&self) -> bool {
        self.pending_print.is_some()
    }

    pub fn design(&self) -> &LabelDesign {
        self.label_set.active()
    }

    fn design_mut(&mut self) -> &mut LabelDesign {
        self.label_set.active_mut()
    }

    fn sync_active_label(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.selected_block_id = self.design().blocks.first().map_or(0, |block| block.id);
        self.block_focus_handles.borrow_mut().clear();
        self.batch_preview_index = 0;
        self.sync_window_title(window);
        self.sync_inputs_from_selection(window, cx);
        self.recompute_batch_and_preview(window, cx);
    }

    pub(crate) fn select_label(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.label_set.select(index) {
            self.sync_active_label(window, cx);
        }
    }

    pub(crate) fn add_label(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self
            .label_set
            .add(|name| self.templates.iter().any(|template| template.name == name))
        {
            self.sync_active_label(window, cx);
        }
    }

    pub(crate) fn duplicate_label(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if window.has_active_dialog(cx) {
            return;
        }
        if !self
            .label_set
            .duplicate(|name| self.templates.iter().any(|template| template.name == name))
        {
            window.push_notification(
                Notification::new()
                    .title("Label Set Full")
                    .message(format!("A set holds at most {MAX_LABELS} labels."))
                    .with_type(NotificationType::Warning),
                cx,
            );
            return;
        }
        self.sidebar_tab = SidebarTab::Labels;
        if !self.config.show_left_sidebar {
            self.toggle_sidebar(cx);
        }
        self.sync_active_label(window, cx);
    }

    pub(crate) fn confirm_remove_label(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.label_set.labels().len() <= 1 || window.has_active_dialog(cx) {
            return;
        }
        let index = self.label_set.active_index();
        let description = format!(
            "Remove label {} from the set? Unsaved edits to this label will be lost.",
            index + 1
        );
        let view = cx.entity().downgrade();
        window.open_alert_dialog(cx, move |dialog, _, _| {
            let view = view.clone();
            dialog
                .confirm()
                .title("Remove Label?")
                .description(description.clone())
                .ok_text("Remove")
                .ok_variant(ButtonVariant::Danger)
                .on_ok(move |_, window, cx| {
                    let _ = view.update(cx, |this, cx| {
                        if this.label_set.active_index() == index && this.label_set.remove() {
                            this.sync_active_label(window, cx);
                        }
                    });
                    true
                })
        });
    }

    pub(crate) fn move_label(&mut self, delta: isize, cx: &mut Context<Self>) {
        if self.label_set.move_active(delta) {
            cx.notify();
        }
    }

    pub(crate) fn print_count(&self) -> Result<usize, String> {
        if let Some(error) = &self.batch_error {
            return Err(error.clone());
        }
        self.label_set.print_count(self.batch_labels.len())
    }

    pub fn active_device_info(&self) -> ptouch_core::device::DeviceInfo {
        self.printer
            .as_ref()
            .map(PrinterSnapshot::device_info)
            .unwrap_or_else(default_e720bt_device_info)
    }

    pub fn selected_block(&self) -> Option<&LabelBlock> {
        self.design()
            .blocks
            .iter()
            .find(|b| b.id == self.selected_block_id)
    }

    fn selected_block_mut(&mut self) -> Option<&mut LabelBlock> {
        let id = self.selected_block_id;
        self.design_mut().blocks.iter_mut().find(|b| b.id == id)
    }

    pub fn select_block(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        if !self.design().blocks.iter().any(|block| block.id == id) {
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
        let id = self.design_mut().add_block(kind);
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
        if target < 0 || target as usize >= self.design().blocks.len() {
            return;
        }
        self.design_mut().blocks.swap(index, target as usize);
        self.recompute_batch_and_preview(window, cx);
    }

    pub fn toggle_block_enabled(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(blk) = self.design_mut().blocks.iter_mut().find(|b| b.id == id) {
            blk.enabled = !blk.enabled;
            self.recompute_batch_and_preview(window, cx);
        }
    }

    pub fn remove_block(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        if self.design().blocks.len() <= 1 {
            return;
        }
        self.design_mut().blocks.retain(|b| b.id != id);
        if self.selected_block_id == id {
            self.selected_block_id = self.design().blocks.first().map(|b| b.id).unwrap_or(0);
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
        f(self.design_mut());
        self.label_set.sync_print_setup();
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
            labelapp_core::BlockKind::Text {
                content,
                font_family,
                ..
            } => {
                self.text_area_state.update(cx, |state, cx| {
                    state.set_value(placeholder_content(content), window, cx);
                });
                self.font_select_state.update(cx, |state, cx| {
                    state.set_selected_value(&font_family, window, cx);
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
        match self.batch.expand(self.design()) {
            Ok(labels) => {
                self.batch_labels = labels;
                self.batch_error = None;
                if self.batch_preview_index >= self.batch_labels.len() {
                    self.batch_preview_index = self.batch_labels.len().saturating_sub(1);
                }
            }
            Err(err) => {
                self.batch_error = Some(err.to_string());
                self.batch_labels = vec![self.design().clone()];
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
        let palette = tape_palette(self.design().tape);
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
            .unwrap_or(self.label_set.active());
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
        self.design_mut().tape.width_mm = width_mm;
        self.label_set.sync_print_setup();
        self.config.offline_tape.width_mm = width_mm;
        let _ = self.store.save_config(&self.config);
        self.recompute_batch_and_preview(window, cx);
    }

    pub fn set_tape_preset(&mut self, spec: TapeSpec, window: &mut Window, cx: &mut Context<Self>) {
        if self.printer.is_some() {
            return;
        }
        self.design_mut().tape = spec;
        self.label_set.sync_print_setup();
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
        let tape_width = self.design().tape.width_mm;
        let print = self.design().print;
        if !printer
            .loaded_tape()
            .is_some_and(|tape| tape.media_width == tape_width)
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

        let labels = match self.label_set.expand_for_print(&self.batch, &self.batch_labels) {
            Ok(labels) => labels,
            Err(error) => {
                window.push_notification(
                    Notification::new()
                        .title("Cannot Print Set")
                        .message(error)
                        .with_type(NotificationType::Error),
                    cx,
                );
                return;
            }
        };
        let device = printer.device_info();
        let jobs = match self.renderer.render_print_jobs(&labels, &device, print.copies) {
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
            media_width_mm: tape_width,
        };
        match self.printer_service.print_jobs(
            jobs,
            print.chain_print,
            print.effective_precut(),
            target,
        ) {
            Ok(cancellation) => {
                self.pending_print = Some(PendingPrint::new(
                    &self.label_set.labels()[0],
                    &printer.model_name,
                    cancellation,
                ));
                perform_haptic(HapticPattern::Generic);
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
                self.design_mut().tape = self.config.offline_tape;
                self.label_set.sync_print_setup();
                if !self.is_printing() {
                    self.status_message = "USB disconnected · Simulator mode".to_string();
                }
                self.push_log("USB disconnected · Simulator mode");
                self.recompute_batch_and_preview(window, cx);
            }
            PrinterEvent::Connected(snap) => {
                let loaded_tape = snap.loaded_tape();
                if let Some(tape) = loaded_tape {
                    self.design_mut().tape = TapeSpec {
                        width_mm: tape.media_width,
                        tape_color: tape.tape_color,
                        text_color: tape.text_color,
                    };
                    self.label_set.sync_print_setup();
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
                perform_haptic(HapticPattern::Alignment);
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
                perform_haptic(HapticPattern::Generic);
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

    pub fn check_for_updates(
        &mut self,
        manual: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match &self.update_status {
            UpdateStatus::Checking => return,
            UpdateStatus::Downloading { .. } => {
                if manual {
                    window.push_notification(
                        Notification::new()
                            .title("Downloading Update")
                            .message("A LabelApp update is already downloading.")
                            .with_type(NotificationType::Info),
                        cx,
                    );
                }
                return;
            }
            UpdateStatus::ReadyToRestart { release, .. } => {
                if manual {
                    window.push_notification(
                        Notification::new()
                            .title("Update Ready")
                            .message(format!(
                                "Version {} is staged. Click Update & Restart in the title bar.",
                                release.version
                            ))
                            .with_type(NotificationType::Success),
                        cx,
                    );
                }
                return;
            }
            _ => {}
        }
        self.updater.check_for_updates(manual);
    }

    pub fn start_update_download(
        &mut self,
        release: UpdateRelease,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Err(err) = labelapp_updater::detect_installed_app_bundle() {
            window.push_notification(
                Notification::new()
                    .title("Cannot Self-Update Here")
                    .message(format!(
                        "{err} Open {}",
                        labelapp_updater::GITHUB_RELEASES_PAGE_URL
                    ))
                    .with_type(NotificationType::Warning)
                    .autohide(false)
                    .action(|_, _, _| {
                        Button::new("open-releases")
                            .label("Open Releases")
                            .on_click(|_, _, cx| {
                                cx.open_url(labelapp_updater::GITHUB_RELEASES_PAGE_URL);
                            })
                    }),
                cx,
            );
            return;
        }
        self.update_status = UpdateStatus::Downloading {
            release: release.clone(),
            downloaded_bytes: 0,
            total_bytes: None,
        };
        self.updater.download_and_stage(release);
        cx.notify();
    }

    pub fn skip_update_version(&mut self, version: String, cx: &mut Context<Self>) {
        self.config.skipped_update_version = Some(version);
        if let Err(err) = self.store.save_config(&self.config) {
            log::warn!("Could not save skipped update version: {err}");
        }
        cx.notify();
    }

    pub fn apply_update_and_restart(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let UpdateStatus::ReadyToRestart {
            staged_app,
            target_app,
            ..
        } = &self.update_status
        else {
            return;
        };
        match labelapp_updater::spawn_apply_and_restart(staged_app, target_app) {
            Ok(()) => {
                perform_haptic(HapticPattern::Generic);
                cx.quit();
            }
            Err(err) => {
                window.push_notification(
                    Notification::new()
                        .title("Update Failed")
                        .message(err.to_string())
                        .with_type(NotificationType::Error),
                    cx,
                );
            }
        }
    }

    fn push_update_available_notification(
        &self,
        release: UpdateRelease,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        struct UpdateAvailableNotification;

        let tokens = AppTokens::from_theme(cx.theme());
        let version = release.version.clone();
        let release_for_install = release.clone();
        let version_for_skip = release.version;
        let view_for_install = cx.entity().clone();
        let view_for_later = cx.entity().clone();

        window.push_notification(
            Notification::new()
                .id::<UpdateAvailableNotification>()
                .icon(Icon::new(IconName::CircleArrowDown).text_color(tokens.info))
                .title("Update Available")
                .message(format!(
                    "Version {version} is available to download and install."
                ))
                .autohide(false)
                .content(move |_, _, cx| {
                    let notif_install = cx.entity().clone();
                    let notif_later = notif_install.clone();
                    let rel = release_for_install.clone();
                    let ver = version_for_skip.clone();
                    let v_install = view_for_install.clone();
                    let v_later = view_for_later.clone();
                    UpdateNoticeActions::new(
                        move |window, cx| {
                            notif_install.update(cx, |n, cx| n.dismiss(window, cx));
                            v_install.update(cx, |this, cx| {
                                this.start_update_download(rel.clone(), window, cx);
                            });
                        },
                        move |window, cx| {
                            notif_later.update(cx, |n, cx| n.dismiss(window, cx));
                            v_later.update(cx, |this, cx| {
                                this.skip_update_version(ver.clone(), cx);
                            });
                        },
                    )
                    .into_any_element()
                }),
            cx,
        );
    }

    fn handle_update_event(
        &mut self,
        evt: UpdateEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match evt {
            UpdateEvent::Checking { .. } => {
                self.update_status = UpdateStatus::Checking;
                cx.notify();
            }
            UpdateEvent::UpToDate {
                current_version,
                manual,
            } => {
                self.update_status = UpdateStatus::UpToDate;
                if manual {
                    window.push_notification(
                        Notification::new()
                            .title("You're Up to Date")
                            .message(format!(
                                "LabelApp v{current_version} is the latest version."
                            ))
                            .with_type(NotificationType::Info),
                        cx,
                    );
                }
                cx.notify();
            }
            UpdateEvent::Available { release, manual } => {
                let skipped = !manual
                    && self.config.skipped_update_version.as_deref()
                        == Some(release.version.as_str());
                self.update_status = UpdateStatus::Available(release.clone());
                if !skipped {
                    self.push_update_available_notification(release, window, cx);
                }
                cx.notify();
            }
            UpdateEvent::DownloadProgress {
                release,
                downloaded_bytes,
                total_bytes,
            } => {
                self.update_status = UpdateStatus::Downloading {
                    release,
                    downloaded_bytes,
                    total_bytes,
                };
                cx.notify();
            }
            UpdateEvent::ReadyToRestart {
                release,
                staged_app,
                target_app,
            } => {
                let version = release.version.clone();
                self.update_status = UpdateStatus::ReadyToRestart {
                    release,
                    staged_app,
                    target_app,
                };
                perform_haptic(HapticPattern::Generic);
                window.push_notification(
                    Notification::new()
                        .title("Update Ready")
                        .message(format!(
                            "Version {version} is ready. Click Update & Restart in the title bar."
                        ))
                        .with_type(NotificationType::Success),
                    cx,
                );
                cx.notify();
            }
            UpdateEvent::Error { message, manual } => {
                self.update_status = UpdateStatus::Error(message.clone());
                if manual {
                    window.push_notification(
                        Notification::new()
                            .title("Update Check Failed")
                            .message(message)
                            .with_type(NotificationType::Error),
                        cx,
                    );
                } else {
                    log::debug!("Background update check failed: {message}");
                }
                cx.notify();
            }
        }
    }

    pub fn open_save_template_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if window.has_active_dialog(cx) {
            return;
        }
        let name_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(self.design().name.clone())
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
                            this.design_mut().name = next_name;
                            this.sync_window_title(window);
                        }
                        match this.store.save_template(this.design()) {
                            Ok(saved) => {
                                this.templates = this.store.list_templates().unwrap_or_default();
                                perform_haptic(HapticPattern::Generic);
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
        design: LabelDesign,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.request_replace_label_set(design, false, window, cx);
    }

    fn request_replace_label_set(
        &mut self,
        design: LabelDesign,
        focus_new_label: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if window.has_active_dialog(cx) {
            return;
        }
        let count = self.label_set.labels().len();
        if count == 1 {
            self.replace_label_set(design, focus_new_label, window, cx);
            return;
        }
        let view = cx.entity().downgrade();
        window.open_alert_dialog(cx, move |dialog, _, _| {
            let view = view.clone();
            let design = design.clone();
            dialog
                .confirm()
                .title("Replace Label Set?")
                .description(format!("This replaces all {count} labels in the current set."))
                .ok_text("Replace")
                .ok_variant(ButtonVariant::Danger)
                .on_ok(move |_, window, cx| {
                    let _ = view.update(cx, |this, cx| {
                        this.replace_label_set(design.clone(), focus_new_label, window, cx);
                    });
                    true
                })
        });
    }

    fn replace_label_set(
        &mut self,
        mut design: LabelDesign,
        focus_new_label: bool,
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
        self.label_set = LabelSet::new(design);
        self.sync_active_label(window, cx);
        if focus_new_label {
            let view = cx.entity().downgrade();
            window.defer(cx, move |window, cx| {
                let _ = view.update(cx, |this, cx| {
                    this.focus_primary_editor(window, cx);
                    this.text_area_state.update(cx, |state, cx| {
                        state.select_all(window, cx);
                    });
                });
            });
        }
    }

    pub fn menu_state(&self) -> crate::menu::MenuState {
        crate::menu::MenuState {
            show_left_sidebar: self.config.show_left_sidebar,
            show_right_inspector: self.config.show_right_inspector,
            show_batch: self.config.show_right_inspector && self.folders.batch_mode,
            zoom: self.zoom,
            pixel_grid: self.pixel_grid,
            haptic_feedback: self.config.haptic_feedback,
        }
    }

    pub(crate) fn sync_menus(&self, cx: &App) {
        crate::menu::sync_menus(self.menu_state(), cx);
    }

    fn sync_window_title(&self, window: &mut Window) {
        window.set_window_title(&format!("{} — LabelApp", self.design().name));
    }

    pub fn block_focus_handle(&self, id: u64, cx: &App) -> FocusHandle {
        self.block_focus_handles
            .borrow_mut()
            .entry(id)
            .or_insert_with(|| cx.focus_handle())
            .clone()
    }

    pub fn focus_primary_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.config.show_right_inspector {
            self.config.show_right_inspector = true;
            let _ = self.store.save_config(&self.config);
            self.sync_menus(cx);
        }
        self.folders.block = true;
        match self.selected_block().map(|b| &b.kind) {
            Some(BlockKind::Text { .. }) => {
                self.text_area_state.update(cx, |state, cx| {
                    state.focus(window, cx);
                });
            }
            Some(BlockKind::QrCode { .. } | BlockKind::Barcode { .. }) => {
                self.code_value_state.update(cx, |state, cx| {
                    state.focus(window, cx);
                });
            }
            _ => {
                self.focus_handle.focus(window, cx);
            }
        }
        cx.notify();
    }

    pub fn focus_blocks_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sidebar_tab = SidebarTab::Blocks;
        if !self.config.show_left_sidebar {
            self.config.show_left_sidebar = true;
            let _ = self.store.save_config(&self.config);
            self.sync_menus(cx);
        }
        let handle = self.block_focus_handle(self.selected_block_id, cx);
        cx.notify();
        window.defer(cx, move |window, cx| {
            handle.focus(window, cx);
        });
    }

    pub fn open_font_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let is_text = matches!(
            self.selected_block().map(|b| &b.kind),
            Some(BlockKind::Text { .. })
        );
        if !is_text {
            if let Some(first_text_id) = self
                .design()
                .blocks
                .iter()
                .find(|b| matches!(b.kind, BlockKind::Text { .. }))
                .map(|b| b.id)
            {
                self.select_block(first_text_id, window, cx);
            } else {
                window.push_notification(
                    Notification::new()
                        .title("No Text Block")
                        .message("Add a Text block (⌘⌥1) before choosing a font.")
                        .with_type(NotificationType::Info),
                    cx,
                );
                return;
            }
        }
        if !self.config.show_right_inspector {
            self.config.show_right_inspector = true;
            let _ = self.store.save_config(&self.config);
            self.sync_menus(cx);
        }
        self.folders.block = true;
        cx.notify();

        let font_select = self.font_select_state.clone();
        window.defer(cx, move |window, cx| {
            let trigger_focus = font_select.read(cx).focus_handle(cx);
            trigger_focus.focus(window, cx);
            window.dispatch_action(Box::new(gpui_kit::base::actions::SelectDown), cx);
        });
    }

    pub fn add_block_and_focus(
        &mut self,
        kind: BlockKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        perform_haptic(HapticPattern::Generic);
        self.add_block(kind, window, cx);
        self.focus_primary_editor(window, cx);
        match self.selected_block().map(|b| &b.kind) {
            Some(BlockKind::Text { .. }) => {
                self.text_area_state.update(cx, |state, cx| {
                    state.select_all(window, cx);
                });
            }
            Some(BlockKind::QrCode { .. } | BlockKind::Barcode { .. }) => {
                self.code_value_state.update(cx, |state, cx| {
                    state.select_all(window, cx);
                });
            }
            _ => {}
        }
    }

    pub fn step_selected_block(
        &mut self,
        delta: isize,
        focus_editor: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let len = self.design().blocks.len();
        if len <= 1 {
            return;
        }
        let current_idx = self
            .design()
            .blocks
            .iter()
            .position(|b| b.id == self.selected_block_id)
            .unwrap_or(0);
        let next_idx = (current_idx as isize + delta).rem_euclid(len as isize) as usize;
        if let Some(next_id) = self.design().blocks.get(next_idx).map(|b| b.id) {
            perform_haptic(HapticPattern::LevelChange);
            self.select_block(next_id, window, cx);
            if focus_editor {
                self.focus_primary_editor(window, cx);
            }
        }
    }

    pub fn move_selected_block(
        &mut self,
        delta: isize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(index) = self
            .design()
            .blocks
            .iter()
            .position(|b| b.id == self.selected_block_id)
        {
            let target = index as isize + delta;
            if target >= 0 && (target as usize) < self.design().blocks.len() {
                perform_haptic(HapticPattern::Alignment);
                self.move_block(index, delta, window, cx);
            }
        }
    }

    pub fn toggle_selected_block_enabled(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        perform_haptic(HapticPattern::Generic);
        self.toggle_block_enabled(self.selected_block_id, window, cx);
    }

    pub fn remove_selected_block(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.design().blocks.len() > 1 {
            perform_haptic(HapticPattern::Generic);
            self.remove_block(self.selected_block_id, window, cx);
        }
    }

    pub fn cycle_text_align(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(
            self.selected_block().map(|b| &b.kind),
            Some(BlockKind::Text { .. })
        ) {
            perform_haptic(HapticPattern::Alignment);
            self.update_selected_text(
                |s| {
                    *s.align = match *s.align {
                        BlockTextAlign::Left => BlockTextAlign::Center,
                        BlockTextAlign::Center => BlockTextAlign::Right,
                        BlockTextAlign::Right => BlockTextAlign::Left,
                    };
                },
                window,
                cx,
            );
        }
    }

    pub fn toggle_block_invert(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.selected_block().map(|b| &b.kind) {
            Some(BlockKind::Text { .. }) => {
                perform_haptic(HapticPattern::Generic);
                self.update_selected_text(|s| *s.invert = !*s.invert, window, cx);
            }
            Some(BlockKind::Image { auto_invert, .. }) => {
                let next = !*auto_invert;
                perform_haptic(HapticPattern::Generic);
                self.update_selected_image(None, Some(next), None, window, cx);
            }
            _ => {}
        }
    }

    pub fn toggle_block_center_or_cut(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match self.selected_block().map(|b| &b.kind) {
            Some(BlockKind::Text { .. }) => {
                perform_haptic(HapticPattern::Generic);
                self.update_selected_text(
                    |s| *s.center_vertically = !*s.center_vertically,
                    window,
                    cx,
                );
            }
            Some(BlockKind::Spacer { cut_mark, .. }) => {
                let next = !*cut_mark;
                perform_haptic(HapticPattern::Generic);
                self.update_selected_spacer(None, Some(next), window, cx);
            }
            _ => {}
        }
    }

    pub fn step_font_size(&mut self, delta: f32, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(
            self.selected_block().map(|b| &b.kind),
            Some(BlockKind::Text { .. })
        ) {
            perform_haptic(HapticPattern::LevelChange);
            self.update_selected_text(
                |s| {
                    let current = s.font_size_px.unwrap_or(24.0);
                    *s.font_size_px = Some((current + delta).clamp(10.0, 96.0));
                },
                window,
                cx,
            );
        }
    }

    pub fn step_batch_preview(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        let total = self.batch_labels.len();
        if total <= 1 {
            return;
        }
        let target = self.batch_preview_index as isize + delta;
        if target >= 0 && (target as usize) < total {
            self.batch_preview_index = target as usize;
            perform_haptic(HapticPattern::LevelChange);
            self.rebuild_preview(window, cx);
        }
    }

    pub fn cycle_tape_width(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.printer.is_some() {
            window.push_notification(
                Notification::new()
                    .title("USB Cassette Locked")
                    .message("Tape width is read from the connected printer cassette.")
                    .with_type(NotificationType::Info),
                cx,
            );
            return;
        }
        let widths = TapeSpec::supported_widths_mm();
        let idx = widths
            .iter()
            .position(|&w| w == self.design().tape.width_mm)
            .unwrap_or(0);
        let next = widths[(idx + 1) % widths.len()];
        perform_haptic(HapticPattern::Alignment);
        self.set_tape_width(next, window, cx);
    }

    pub fn set_haptic_feedback(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.config.haptic_feedback = enabled;
        set_haptics_enabled(enabled);
        let _ = self.store.save_config(&self.config);
        self.sync_menus(cx);
        cx.notify();
    }

    pub fn toggle_haptic_feedback(&mut self, cx: &mut Context<Self>) {
        let next = !self.config.haptic_feedback;
        self.set_haptic_feedback(next, cx);
        if next {
            perform_haptic(HapticPattern::Alignment);
        }
    }

    pub fn zoom_in(&mut self, cx: &mut Context<Self>) {
        let next = self.zoom.zoom_in();
        if next != self.zoom {
            perform_haptic(HapticPattern::LevelChange);
            self.set_zoom(next, cx);
        }
    }

    pub fn zoom_out(&mut self, cx: &mut Context<Self>) {
        let next = self.zoom.zoom_out();
        if next != self.zoom {
            perform_haptic(HapticPattern::LevelChange);
            self.set_zoom(next, cx);
        }
    }

    pub fn toggle_force_zoom(&mut self, cx: &mut Context<Self>) {
        let next = match self.zoom {
            PreviewZoom::Fit => PreviewZoom::Scale200,
            _ => PreviewZoom::Fit,
        };
        self.set_zoom(next, cx);
    }

    pub fn new_design(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        perform_haptic(HapticPattern::Generic);
        self.request_replace_label_set(LabelDesign::default(), true, window, cx);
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
            .unwrap_or(self.design());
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

        let result = composite_tape_preview(&self.rendered, preview_design.tape, false)
            .into_rgba()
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
                    labelapp_updater::current_app_version()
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
            ("⌘⇧P", "Command Palette (all actions & templates)"),
            ("⌘T", "Pick Font (type to search, ↑↓, ⏎)"),
            ("⌘⇧E / Tab", "Focus Content Editor / Next Control"),
            ("⌘⇧B", "Focus Blocks List (↑↓ select, ⌥↑↓ reorder)"),
            ("⌘⌥1..5", "Add Text / QR / Barcode / Image / Spacer"),
            ("⌘⌥[ / ⌘⌥]", "Select Previous / Next Block"),
            ("⌃⌘↑ / ⌃⌘↓", "Move Selected Block Earlier / Later"),
            ("⌘⇧H / ⌘⇧⌫", "Toggle Visibility / Remove Selected Block"),
            ("⌘⇧A / ⌘⇧I / ⌘⇧C", "Cycle Align / Invert Ink / Center V"),
            ("⌘⌥= / ⌘⌥- / ⌘⌥0", "Font Size +2px / -2px / Auto-fit"),
            ("⌘N / ⌘S / ⌘O / ⌘E", "New / Save / Open / Export PNG"),
            ("⌘P / ⌘⏎", "Print / Cancel Print"),
            ("⌘D", "Duplicate Label"),
            ("⌘B / ⌘⇧[ / ⌘⇧]", "Toggle Batch / Prev & Next Batch Label"),
            ("⌘0..3 / ⌘= / ⌘-", "Zoom Fit, 1×..3× / Zoom In & Out"),
            ("⌘' / ⌘⇧T", "Pixel Grid / Cycle Tape Width"),
            ("⌘\\ / ⇧⌘\\ / ⇧⌘L", "Sidebars / Browse Library"),
            ("⌘R / ⌘K / ⌘,", "Refresh USB / Feed & Cut / Settings"),
            ("Trackpad Pinch", "Smooth Zoom with Haptic Detents"),
            ("Trackpad Swipe ←→", "Flip Batch Labels (at Fit Zoom)"),
            ("Force Click Stage", "Toggle Fit ↔ 2× Inspection Zoom"),
            ("Force Click Block", "Toggle Block Visibility"),
        ];
        window.open_alert_dialog(cx, |dialog, _, cx| {
            let theme = cx.theme().clone();
            dialog
                .title("Keyboard Shortcuts & Trackpad Gestures")
                .width(px(520.))
                .close_button(true)
                .child(
                    v_flex()
                        .gap_1()
                        .children(SHORTCUTS.iter().map(|(keys, desc)| {
                            h_flex()
                                .justify_between()
                                .items_center()
                                .py_0p5()
                                .child(div().text_xs().text_color(theme.foreground).child(*desc))
                                .child(
                                    div()
                                        .text_xs()
                                        .font_family(theme.mono_font_family.clone())
                                        .text_color(theme.muted_foreground)
                                        .child(*keys),
                                )
                        })),
                )
        });
    }

    pub(crate) fn show_library(&mut self, cx: &mut Context<Self>) {
        self.sidebar_tab = SidebarTab::Library;
        if !self.config.show_left_sidebar {
            self.config.show_left_sidebar = true;
            let _ = self.store.save_config(&self.config);
        }
        self.sync_menus(cx);
        cx.notify();
    }

    pub(crate) fn set_zoom(&mut self, zoom: PreviewZoom, cx: &mut Context<Self>) {
        self.zoom = zoom;
        self.sync_menus(cx);
        cx.notify();
    }

    pub(crate) fn toggle_pixel_grid(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.pixel_grid = !self.pixel_grid;
        self.sync_menus(cx);
        self.rebuild_preview(window, cx);
    }

    pub(crate) fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.config.show_left_sidebar = !self.config.show_left_sidebar;
        let _ = self.store.save_config(&self.config);
        self.sync_menus(cx);
        cx.notify();
    }

    pub(crate) fn toggle_batch(&mut self, cx: &mut Context<Self>) {
        self.folders.batch_mode = !self.folders.batch_mode;
        if self.folders.batch_mode && !self.config.show_right_inspector {
            self.config.show_right_inspector = true;
            let _ = self.store.save_config(&self.config);
        }
        self.sync_menus(cx);
        cx.notify();
    }

    pub(crate) fn toggle_inspector(&mut self, cx: &mut Context<Self>) {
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
                    .text_size(ui_text_size(10.5))
                    .font_family(tokens.mono_font.clone())
                    .text_color(tokens.muted)
                    .child(format!(
                        "{:.1} × {} mm",
                        self.rendered.length_mm, self.design().tape.width_mm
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
                                .text_size(ui_text_size(11.))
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
                                .text_size(ui_text_size(10.))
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
                                .text_size(ui_text_size(11.))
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
                                .text_size(ui_text_size(10.))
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
                                    perform_haptic(HapticPattern::LevelChange);
                                    this.set_zoom(z, cx);
                                }))
                                .child(z.label())
                        }),
                    )
                    .when(matches!(self.zoom, PreviewZoom::Custom(_)), |this| {
                        this.child(
                            div()
                                .px(px(6.))
                                .h(px(22.))
                                .rounded(px(4.))
                                .bg(tokens.accent)
                                .text_color(tokens.accent_fg)
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(ui_text_size(10.))
                                .font_family(tokens.mono_font.clone())
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(self.zoom.label()),
                        )
                    })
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
                            .text_size(ui_text_size(11.))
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
                                .text_size(ui_text_size(13.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(tokens.text)
                                .truncate()
                                .child(self.design().name.clone()),
                        )
                        .child(PrinterStatusPill::new(
                            self.printer.clone(),
                            self.design().tape,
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
                        .when_some(
                            match &self.update_status {
                                UpdateStatus::ReadyToRestart { release, .. } => Some((
                                    UpdateTitlebarKind::ReadyToRestart {
                                        version: release.version.clone(),
                                    },
                                    None,
                                )),
                                UpdateStatus::Downloading { release, .. } => Some((
                                    UpdateTitlebarKind::Downloading {
                                        version: release.version.clone(),
                                        percent: self
                                            .update_status
                                            .download_fraction()
                                            .map(|f| (f * 100.0).round() as u8),
                                    },
                                    None,
                                )),
                                UpdateStatus::Available(release) => Some((
                                    UpdateTitlebarKind::Available {
                                        version: release.version.clone(),
                                    },
                                    Some(release.clone()),
                                )),
                                _ => None,
                            },
                            |this, (kind, avail_release)| {
                                let is_restart =
                                    matches!(kind, UpdateTitlebarKind::ReadyToRestart { .. });
                                this.child(UpdateTitlebarControl::new(
                                    kind,
                                    cx.listener_fn0(move |this, window, cx| {
                                        if is_restart {
                                            this.apply_update_and_restart(window, cx);
                                        } else if let Some(rel) = avail_release.clone() {
                                            this.start_update_download(rel, window, cx);
                                        }
                                    }),
                                ))
                            },
                        )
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
                                .label(if printing {
                                    "Cancel".to_string()
                                } else {
                                    match self.print_count() {
                                        Ok(count) if count > 1 => format!("Print ({count})"),
                                        _ if self.label_set.labels().len() > 1 => "Print Set".into(),
                                        _ => "Print".into(),
                                    }
                                })
                                .tooltip("Print / Cancel (⌘P)")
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
        .filmstrip(filmstrip)
        .on_zoom_change(cx.listener_fn(|this, next_zoom, _, cx| {
            this.set_zoom(next_zoom, cx);
        }))
        .on_batch_step(cx.listener_fn(|this, delta, w, cx| {
            this.step_batch_preview(delta, w, cx);
        }))
        .on_force_press(cx.listener_fn0(|this, _, cx| {
            this.toggle_force_zoom(cx);
        }));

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
                            let next =
                                (bounds.right() - event.event.position.x).clamp(px(240.), px(380.));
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
                    .child(render_sidebar(self, window, cx))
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
                            .text_size(ui_text_size(10.5))
                            .text_color(tokens.muted)
                            .child(self.status_message.clone()),
                    ),
            )
            .child(
                div()
                    .text_size(ui_text_size(10.5))
                    .font_family(tokens.mono_font.clone())
                    .text_color(tokens.text)
                    .child(format!(
                        "{:.1} × {} mm  ·  {} × {} px @ {} DPI",
                        self.rendered.length_mm,
                        self.design().tape.width_mm,
                        self.rendered.bitmap.width(),
                        self.rendered.printable_px,
                        self.rendered.dpi
                    )),
            )
            .right(
                div()
                    .text_size(ui_text_size(10.))
                    .font_family(tokens.mono_font.clone())
                    .text_color(tokens.muted)
                    .child("⌘⇧P Commands · ⌘T Font · ⌘P Print · ⌘/ Shortcuts"),
            );

        v_flex()
            .size_full()
            .track_focus(&self.focus_handle)
            .bg(theme.background)
            .text_color(theme.foreground)
            .on_action(cx.listener(|this, _: &PrintLabel, w, cx| {
                this.print_or_cancel(w, cx);
            }))
            .on_action(cx.listener(|this, _: &DuplicateLabel, w, cx| {
                this.duplicate_label(w, cx);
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
            .on_action(cx.listener(|this, _: &ZoomIn, _, cx| {
                this.zoom_in(cx);
            }))
            .on_action(cx.listener(|this, _: &ZoomOut, _, cx| {
                this.zoom_out(cx);
            }))
            .on_action(cx.listener(|this, _: &TogglePixelGrid, w, cx| {
                this.toggle_pixel_grid(w, cx);
            }))
            .on_action(cx.listener(|_, _: &OpenCommandPalette, w, cx| {
                open_command_palette(w, cx);
            }))
            .on_action(cx.listener(|this, _: &PickFont, w, cx| {
                this.open_font_picker(w, cx);
            }))
            .on_action(cx.listener(|this, _: &FocusEditor, w, cx| {
                this.focus_primary_editor(w, cx);
            }))
            .on_action(cx.listener(|this, _: &FocusBlocks, w, cx| {
                this.focus_blocks_list(w, cx);
            }))
            .on_action(cx.listener(|this, _: &AddTextBlock, w, cx| {
                this.add_block_and_focus(BlockKind::default_text(), w, cx);
            }))
            .on_action(cx.listener(|this, _: &AddQrBlock, w, cx| {
                this.add_block_and_focus(BlockKind::default_qr(), w, cx);
            }))
            .on_action(cx.listener(|this, _: &AddBarcodeBlock, w, cx| {
                this.add_block_and_focus(BlockKind::default_barcode(), w, cx);
            }))
            .on_action(cx.listener(|this, _: &AddImageBlock, w, cx| {
                this.add_block_and_focus(BlockKind::default_image(), w, cx);
            }))
            .on_action(cx.listener(|this, _: &AddSpacerBlock, w, cx| {
                this.add_block_and_focus(BlockKind::default_spacer(), w, cx);
            }))
            .on_action(cx.listener(|this, _: &SelectPrevBlock, w, cx| {
                this.step_selected_block(-1, false, w, cx);
            }))
            .on_action(cx.listener(|this, _: &SelectNextBlock, w, cx| {
                this.step_selected_block(1, false, w, cx);
            }))
            .on_action(cx.listener(|this, _: &MoveBlockEarlier, w, cx| {
                this.move_selected_block(-1, w, cx);
            }))
            .on_action(cx.listener(|this, _: &MoveBlockLater, w, cx| {
                this.move_selected_block(1, w, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleBlockEnabled, w, cx| {
                this.toggle_selected_block_enabled(w, cx);
            }))
            .on_action(cx.listener(|this, _: &DeleteBlock, w, cx| {
                this.remove_selected_block(w, cx);
            }))
            .on_action(cx.listener(|this, _: &CycleTextAlign, w, cx| {
                this.cycle_text_align(w, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleTextInvert, w, cx| {
                this.toggle_block_invert(w, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleCenterVertically, w, cx| {
                this.toggle_block_center_or_cut(w, cx);
            }))
            .on_action(cx.listener(|this, _: &FontSizeAuto, w, cx| {
                perform_haptic(HapticPattern::Alignment);
                this.update_selected_text(|s| *s.font_size_px = None, w, cx);
            }))
            .on_action(cx.listener(|this, _: &FontSizeLarger, w, cx| {
                this.step_font_size(2.0, w, cx);
            }))
            .on_action(cx.listener(|this, _: &FontSizeSmaller, w, cx| {
                this.step_font_size(-2.0, w, cx);
            }))
            .on_action(cx.listener(|this, _: &PrevBatchLabel, w, cx| {
                this.step_batch_preview(-1, w, cx);
            }))
            .on_action(cx.listener(|this, _: &NextBatchLabel, w, cx| {
                this.step_batch_preview(1, w, cx);
            }))
            .on_action(cx.listener(|this, _: &CycleTapeWidth, w, cx| {
                this.cycle_tape_width(w, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleHaptics, _, cx| {
                this.toggle_haptic_feedback(cx);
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
