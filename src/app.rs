use std::collections::VecDeque;

use crate::data::bounds::NumericBounds;
use crate::data::slice::{Bounds, Slice2D};
use crate::data::{PointCoordinates, Variable};
pub use crate::render::colors::ScaleMode;
use crate::render::colors::{Palette, discover_colormaps};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Generation(pub u64);

pub const DEFAULT_DECODED_WORKING_SET_LIMIT: usize = 512 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadingState {
    Idle,
    Loading,
    Ready,
    Error,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    Quit,
    SelectVariable(usize),
    SelectVariableAt(usize),
    MoveTime(isize),
    SetTime(usize),
    MoveDepth(isize),
    SetDepth(usize),
    ToggleSidebarFocus,
    MoveDepthCursor(isize),
    ApplyDepthCursor,
    CycleFixedDimension(isize),
    MoveFixedDimension(isize),
    PointerScroll {
        x: u16,
        y: u16,
        delta: isize,
    },
    SetBounds(Bounds),
    ToggleHelp,
    UpdateVariableQuery(String),
    Resize {
        width: u16,
        height: u16,
    },
    CyclePalette,
    TogglePaletteReverse,
    ToggleVerticalFlip,
    OpenPalettePicker,
    MovePalettePicker(isize),
    TogglePalettePickerReverse,
    CommitPalettePicker,
    CancelPalettePicker,
    CycleImageFilter,
    ExportCurrent,
    AutomaticLimits,
    ManualLimits {
        min: f64,
        max: f64,
    },
    OpenLimits,
    OpenFilter,
    ClearFilter,
    OpenCommandPalette,
    OpenVariableSearch,
    SubmitVariableSearch,
    ExecuteCommandPalette,
    ExecutePaletteChoice(usize),
    InputChar(char),
    DeleteInput,
    ApplyLimitDraft,
    NextLimitField,
    OpenViewBounds,
    ApplyViewBounds,
    CancelViewBounds,
    FocusLimitField(LimitField),
    FocusAxisField(AxisField),
    Zoom(Bounds),
    ResetZoom,
    ResetVariableView,
    Pan {
        rows: isize,
        cols: isize,
    },
    BeginDrag {
        x: u16,
        y: u16,
        zoom: bool,
    },
    UpdateDrag {
        x: u16,
        y: u16,
    },
    CancelDrag,
    OpenAxisOverlay,
    CycleAxis(isize),
    ActivatePoint,
    OpenPlot,
    SetPlotKind(PlotKind),
    CyclePlotAxis(isize),
    FocusPlotAxis(PlotAxisField),
    TogglePointSelection,
    Pointer {
        x: u16,
        y: u16,
    },
    HoverPoint {
        x: u16,
        y: u16,
        row: usize,
        col: usize,
        value: Option<f64>,
    },
    ClearHover,
    SelectPoint {
        row: usize,
        col: usize,
    },
    MouseClick {
        x: u16,
        y: u16,
        right: bool,
    },
    MouseRelease {
        x: u16,
        y: u16,
    },
    PaletteMove(isize),
    SetAxes {
        x: String,
        y: String,
    },
    ToggleGridMode,
    ToggleLandBorders,
    ToggleMapTiles,
    ConfirmTileConsent,
    CycleTilePreset,
    OpenTilePreset,
    MoveTilePreset(isize),
    CommitTilePreset,
    ClearTileCache,
    ConfirmClearTileCache,
    ToggleColorScaleScope,
    ToggleScale,
    TogglePlayback,
    IncreasePlaybackSpeed,
    DecreasePlaybackSpeed,
    TickPlayback,
    PreviousFile,
    NextFile,
    OpenFormulaEditor,
    SubmitFormula,
    FormulaMove(isize),
    RemoveFormula,
}

#[derive(Debug, Clone)]
pub enum Effect {
    ReadSlice {
        generation: Generation,
        variable: String,
    },
    ResolveViewBounds {
        generation: Generation,
        variable: String,
        x_axis: String,
        y_axis: String,
        bounds: NumericBounds,
    },
}

#[derive(Debug, Clone)]
pub struct TileViewState {
    /// Opt-in streamed tile backdrop; off by default (no network until on).
    pub enabled: bool,
    pub preset: crate::render::tiles::preset::PresetId,
    /// First-use network consent, recorded once per session.
    pub consent: bool,
    /// Highlighted row in the preset picker overlay.
    pub preset_index: usize,
    /// One-time Positron keyless-watermark notice per session.
    pub positron_notice_shown: bool,
}

impl Default for TileViewState {
    fn default() -> Self {
        Self {
            enabled: false,
            preset: crate::render::tiles::preset::PresetId::Osm,
            consent: false,
            preset_index: 0,
            positron_notice_shown: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ViewModel {
    pub generation: Generation,
    /// Independent generation for plot/time-series work. Plot reads may run
    /// concurrently with map-slice reads and must not invalidate a slice that
    /// is still being loaded.
    pub plot_generation: Generation,
    pub bounds_generation: Generation,
    pub loading: LoadingState,
    pub slice: Option<Slice2D>,
    pub flip_vertical: bool,
    pub decoded_bytes: usize,
    pub decoded_limit: usize,
    pub collection_diagnostics: Vec<String>,
    pub collection_progress: Option<(usize, usize)>,
    pub status: String,
    pub selected_variable: Option<String>,
    pub time_index: usize,
    pub time_length: usize,
    pub time_label: Option<String>,
    pub timeline: Vec<TimelinePoint>,
    pub level_label: Option<String>,
    pub playing: bool,
    pub playback_speed: f32,
    pub depth_index: usize,
    pub depth_length: usize,
    pub depth_cursor: usize,
    pub sidebar_focused: bool,
    pub level_labels: Vec<String>,
    pub help_visible: bool,
    pub palette: Palette,
    pub palette_catalog: Vec<Palette>,
    pub palette_picker: Option<PalettePickerState>,
    pub limits: Option<(f64, f64)>,
    pub global_limits: Option<(f64, f64)>,
    pub limits_manual: bool,
    pub filter_range: Option<(f64, f64)>,
    pub limit_draft: Option<LimitDraft>,
    pub axis_draft: Option<AxisDraft>,
    pub view_bounds_draft: Option<ViewBoundsDraft>,
    pub palette_query: String,
    pub palette_index: usize,
    pub zoom_bounds: Option<Bounds>,
    pub zoom_approximation: Option<String>,
    pub full_bounds: Option<Bounds>,
    pub drag: Option<crate::events::mouse::DragState>,
    pub overlay: Option<Overlay>,
    pub cursor: Option<(u16, u16)>,
    pub hover_point: Option<MapPoint>,
    pub selected_point: Option<(usize, usize)>,
    pub selected_points: Vec<(usize, usize)>,
    pub selected_coordinates: PointCoordinates,
    pub time_series: Vec<(f64, f64)>,
    pub time_series_labels: Vec<String>,
    pub plot_series: Vec<PlotSeries>,
    pub plot_draft: PlotDraft,
    pub variable_search_active: bool,
    pub variable_browser_index: usize,
    pub x_axis: Option<String>,
    pub y_axis: Option<String>,
    pub axis_options: Vec<String>,
    pub fixed_dimensions: Vec<FixedDimension>,
    pub focused_fixed_dimension: usize,
    pub grid_mode: GridMode,
    pub show_land_borders: bool,
    pub tiles: TileViewState,
    pub scale_mode: ScaleMode,
    pub color_scale_scope: ColorScaleScope,
    pub is_diff: bool,
    /// Expression being typed in the formula editor.
    pub formula_draft: String,
    /// Formulas defined this session, as entered (`name = expr` or `expr`).
    pub formulas: Vec<String>,
    pub formula_index: Option<usize>,
    /// Labels of opened datasets, addressed in formulas as `NAME[n]`.
    pub formula_datasets: Vec<String>,
    /// Variable to select once the formula sources are rebuilt.
    pub formula_request: Option<String>,
    pub formulas_changed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixedDimension {
    pub name: String,
    pub index: usize,
    pub length: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PalettePickerState {
    pub focused_palette: Palette,
    pub query: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimelinePoint {
    pub source_index: usize,
    pub local_index: usize,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MapPoint {
    pub x: u16,
    pub y: u16,
    pub row: usize,
    pub col: usize,
    pub value: Option<f64>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overlay {
    Limits,
    Filter,
    Axis,
    TimeSeries,
    Plot,
    CommandPalette,
    Formula,
    PalettePicker,
    ViewBounds,
    TileConsent,
    TilePreset,
    TileClear,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputMode {
    Normal,
    VariableSearch,
    Sidebar,
    TextOverlay(Overlay),
    PlotOverlay,
    Help,
}

impl ViewModel {
    pub fn input_mode(&self) -> InputMode {
        if self.variable_search_active {
            InputMode::VariableSearch
        } else if let Some(overlay) = self.overlay {
            match overlay {
                Overlay::Limits
                | Overlay::Filter
                | Overlay::Axis
                | Overlay::CommandPalette
                | Overlay::Formula
                | Overlay::PalettePicker => InputMode::TextOverlay(overlay),
                Overlay::ViewBounds => InputMode::TextOverlay(overlay),
                Overlay::TileConsent | Overlay::TilePreset | Overlay::TileClear => {
                    InputMode::TextOverlay(overlay)
                }
                Overlay::Plot | Overlay::TimeSeries => InputMode::PlotOverlay,
            }
        } else if self.help_visible {
            InputMode::Help
        } else if self.sidebar_focused {
            InputMode::Sidebar
        } else {
            InputMode::Normal
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlotKind {
    TimeSeries,
    Scatter,
    Histogram,
    Cdf,
    VerticalProfile,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlotSeries {
    pub point: (usize, usize),
    pub label: String,
    pub data: Vec<(f64, f64)>,
    pub labels: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlotAxisField {
    X,
    Y,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlotXAxis {
    ValidTime,
    SampleIndex,
    Longitude,
    Latitude,
    Dimension(usize),
    Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlotYAxis {
    Value,
    Frequency,
    Density,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlotDraft {
    pub kind: PlotKind,
    pub x_axis: PlotXAxis,
    pub y_axis: PlotYAxis,
    pub active: PlotAxisField,
}

impl Default for PlotDraft {
    fn default() -> Self {
        Self {
            kind: PlotKind::TimeSeries,
            x_axis: PlotXAxis::ValidTime,
            y_axis: PlotYAxis::Value,
            active: PlotAxisField::X,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitField {
    Min,
    Max,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AxisField {
    X,
    Y,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AxisDraft {
    pub x: String,
    pub y: String,
    pub active: AxisField,
    pub replace_active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LimitDraft {
    pub min: String,
    pub max: String,
    pub active: LimitField,
    pub replace_active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewBoundsDraft {
    pub fields: [String; 4],
    pub active: usize,
    pub replace_active: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridMode {
    Logical,
    Projected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorScaleScope {
    CurrentView,
    GlobalView,
}

impl ColorScaleScope {
    pub fn name(self) -> &'static str {
        match self {
            Self::CurrentView => "current",
            Self::GlobalView => "global",
        }
    }
}

impl Default for ViewModel {
    fn default() -> Self {
        Self {
            generation: Generation(0),
            plot_generation: Generation(0),
            bounds_generation: Generation(0),
            loading: LoadingState::Idle,
            slice: None,
            flip_vertical: false,
            decoded_bytes: 0,
            decoded_limit: DEFAULT_DECODED_WORKING_SET_LIMIT,
            collection_diagnostics: Vec::new(),
            collection_progress: None,
            status: String::new(),
            selected_variable: None,
            time_index: 0,
            time_length: 1,
            time_label: None,
            timeline: Vec::new(),
            level_label: None,
            playing: false,
            playback_speed: 1.0,
            depth_index: 0,
            depth_length: 1,
            depth_cursor: 0,
            sidebar_focused: false,
            level_labels: Vec::new(),
            help_visible: false,
            palette: Palette::Viridis,
            palette_catalog: discover_colormaps(),
            palette_picker: None,
            limits: None,
            global_limits: None,
            limits_manual: false,
            filter_range: None,
            limit_draft: None,
            axis_draft: None,
            view_bounds_draft: None,
            palette_query: String::new(),
            palette_index: 0,
            zoom_bounds: None,
            zoom_approximation: None,
            full_bounds: None,
            drag: None,
            overlay: None,
            cursor: None,
            hover_point: None,
            selected_point: None,
            selected_points: Vec::new(),
            selected_coordinates: PointCoordinates::default(),
            time_series: Vec::new(),
            time_series_labels: Vec::new(),
            plot_series: Vec::new(),
            plot_draft: PlotDraft::default(),
            variable_search_active: false,
            variable_browser_index: 0,
            x_axis: None,
            y_axis: None,
            axis_options: Vec::new(),
            fixed_dimensions: Vec::new(),
            focused_fixed_dimension: 0,
            grid_mode: GridMode::Logical,
            // Coastline polygons are an opt-in presentation overlay. Avoid
            // decoding/indexing them during the initial map render; press b
            // or use the command palette to enable them when needed.
            show_land_borders: false,
            tiles: TileViewState::default(),
            scale_mode: ScaleMode::Linear,
            color_scale_scope: ColorScaleScope::CurrentView,
            is_diff: false,
            formula_draft: String::new(),
            formulas: Vec::new(),
            formula_index: None,
            formula_datasets: Vec::new(),
            formula_request: None,
            formulas_changed: false,
        }
    }
}

#[derive(Debug, Default, Clone)]
pub struct AppState {
    pub view: ViewModel,
    pub pending: VecDeque<Effect>,
    pub variables: Vec<Variable>,
    pub variable_query: String,
}

impl AppState {
    pub fn next_generation(&mut self) -> Generation {
        self.view.generation = Generation(self.view.generation.0.saturating_add(1));
        self.view.generation
    }

    pub fn next_plot_generation(&mut self) -> Generation {
        self.view.plot_generation = Generation(self.view.plot_generation.0.saturating_add(1));
        self.view.plot_generation
    }

    pub fn accept_plot(
        &mut self,
        generation: Generation,
        plot_series: Vec<PlotSeries>,
        time_series: Vec<(f64, f64)>,
        time_series_labels: Vec<String>,
        status: String,
    ) -> bool {
        if generation != self.view.plot_generation {
            return false;
        }
        self.view.plot_series = plot_series;
        self.view.time_series = time_series;
        self.view.time_series_labels = time_series_labels;
        self.view.status = status;
        true
    }

    pub fn accept_slice(&mut self, generation: Generation, slice: Slice2D) -> bool {
        if generation != self.view.generation || slice.memory_bytes() > self.view.decoded_limit {
            return false;
        }
        self.set_slice(slice);
        self.view.loading = LoadingState::Ready;
        true
    }

    pub fn accept_view_bounds(
        &mut self,
        generation: Generation,
        result: std::result::Result<Bounds, String>,
    ) -> bool {
        if generation != self.view.bounds_generation {
            return false;
        }
        match result {
            Ok(bounds) => {
                self.view.zoom_bounds = Some(bounds);
                self.view.zoom_approximation = None;
                self.view.drag = None;
                self.view.view_bounds_draft = None;
                if matches!(self.view.overlay, Some(Overlay::ViewBounds)) {
                    self.view.overlay = None;
                }
                self.view.status = "view bounds applied".into();
            }
            Err(error) => {
                if let Some(draft) = self.view.view_bounds_draft.as_mut() {
                    draft.error = Some(error.clone());
                }
                self.view.status = error;
            }
        }
        true
    }

    pub fn set_slice(&mut self, mut slice: Slice2D) {
        slice.flip_vertical = self.view.flip_vertical;
        self.view.decoded_bytes = slice.memory_bytes();
        self.view.slice = Some(slice);
    }

    pub fn reduce(&mut self, command: Command) -> Option<Effect> {
        match command {
            command @ (Command::Quit
            | Command::PreviousFile
            | Command::NextFile
            | Command::SetBounds(_)
            | Command::Resize { .. }
            | Command::SelectVariable(_)
            | Command::SelectVariableAt(_)
            | Command::MoveTime(_)
            | Command::TogglePlayback
            | Command::IncreasePlaybackSpeed
            | Command::DecreasePlaybackSpeed
            | Command::TickPlayback
            | Command::SetTime(_)
            | Command::MoveDepth(_)
            | Command::SetDepth(_)
            | Command::ToggleSidebarFocus
            | Command::MoveDepthCursor(_)
            | Command::ApplyDepthCursor
            | Command::CycleFixedDimension(_)
            | Command::MoveFixedDimension(_)
            | Command::PointerScroll { .. }
            | Command::ToggleHelp
            | Command::UpdateVariableQuery(_)) => self.reduce_navigation(command),
            command @ (Command::CyclePalette
            | Command::TogglePaletteReverse
            | Command::ToggleVerticalFlip
            | Command::CycleImageFilter
            | Command::ExportCurrent
            | Command::AutomaticLimits
            | Command::ResetVariableView
            | Command::ManualLimits { .. }
            | Command::OpenLimits
            | Command::OpenViewBounds
            | Command::OpenFilter
            | Command::ClearFilter
            | Command::OpenCommandPalette
            | Command::OpenPalettePicker
            | Command::MovePalettePicker(_)
            | Command::TogglePalettePickerReverse
            | Command::CommitPalettePicker
            | Command::CancelPalettePicker) => self.reduce_display(command),
            command @ (Command::OpenPlot
            | Command::SetPlotKind(_)
            | Command::CyclePlotAxis(_)
            | Command::FocusPlotAxis(_)) => self.reduce_plot(command),
            command @ (Command::OpenVariableSearch
            | Command::SubmitVariableSearch
            | Command::ExecuteCommandPalette
            | Command::ExecutePaletteChoice(_)
            | Command::InputChar(_)
            | Command::DeleteInput
            | Command::NextLimitField
            | Command::ApplyViewBounds
            | Command::CancelViewBounds
            | Command::FocusLimitField(_)
            | Command::FocusAxisField(_)) => self.reduce_text_input(command),
            command @ (Command::Zoom(_)
            | Command::ResetZoom
            | Command::BeginDrag { .. }
            | Command::UpdateDrag { .. }
            | Command::CancelDrag
            | Command::Pan { .. }) => self.reduce_viewport(command),
            command @ (Command::OpenAxisOverlay
            | Command::CycleAxis(_)
            | Command::ApplyLimitDraft
            | Command::ActivatePoint
            | Command::Pointer { .. }
            | Command::HoverPoint { .. }
            | Command::ClearHover
            | Command::SelectPoint { .. }
            | Command::TogglePointSelection
            | Command::MouseClick { .. }
            | Command::MouseRelease { .. }) => self.reduce_axes_and_points(command),
            command @ (Command::PaletteMove(_)
            | Command::SetAxes { .. }
            | Command::ToggleGridMode
            | Command::ToggleLandBorders
            | Command::ToggleMapTiles
            | Command::ConfirmTileConsent
            | Command::CycleTilePreset
            | Command::OpenTilePreset
            | Command::MoveTilePreset(_)
            | Command::CommitTilePreset
            | Command::ClearTileCache
            | Command::ConfirmClearTileCache
            | Command::ToggleColorScaleScope
            | Command::ToggleScale) => self.reduce_commands(command),
            command @ (Command::OpenFormulaEditor
            | Command::SubmitFormula
            | Command::FormulaMove(_)
            | Command::RemoveFormula) => self.reduce_formula(command),
        }
    }

    fn reduce_formula(&mut self, command: Command) -> Option<Effect> {
        match command {
            Command::OpenFormulaEditor => {
                self.view.help_visible = false;
                self.view.formula_index = None;
                self.view.overlay = Some(Overlay::Formula);
                self.view.status =
                    "formula editor: type an expression, Enter plots it, Esc closes".into();
            }
            Command::SubmitFormula => {
                let text = self.view.formula_draft.trim().to_owned();
                let definition = match crate::data::formula::FormulaDefinition::parse(&text) {
                    Ok(definition) => definition,
                    Err(error) => {
                        self.view.status = error.to_string();
                        return None;
                    }
                };
                let existing = self.view.formulas.iter().position(|stored| {
                    crate::data::formula::FormulaDefinition::parse(stored)
                        .is_ok_and(|stored| stored.name == definition.name)
                });
                match existing {
                    Some(index) if self.view.formulas[index] == text => {}
                    Some(index) => {
                        self.view.formulas[index] = text;
                        self.view.formulas_changed = true;
                    }
                    None => {
                        self.view.formulas.push(text);
                        self.view.formulas_changed = true;
                    }
                }
                self.view.formula_request = Some(definition.name);
                self.view.formula_index = None;
                self.view.overlay = None;
            }
            Command::FormulaMove(delta) => {
                let length = self.view.formulas.len();
                if length == 0 {
                    return None;
                }
                let index = match self.view.formula_index {
                    Some(index) => bounded_index(index, delta, length),
                    None if delta < 0 => length - 1,
                    None => 0,
                };
                self.view.formula_index = Some(index);
                self.view.formula_draft = self.view.formulas[index].clone();
            }
            Command::RemoveFormula => {
                let index = self.view.formula_index?;
                if index < self.view.formulas.len() {
                    let removed = self.view.formulas.remove(index);
                    self.view.formula_draft.clear();
                    self.view.formula_index = None;
                    self.view.formulas_changed = true;
                    self.view.status = format!("removed formula {removed}");
                }
            }
            _ => unreachable!("formula reducer received unrelated command"),
        }
        None
    }

    fn reduce_navigation(&mut self, command: Command) -> Option<Effect> {
        match command {
            Command::Quit => {
                if self.view.variable_search_active {
                    self.view.variable_search_active = false;
                    self.variable_query.clear();
                    self.view.variable_browser_index = 0;
                } else if matches!(self.view.overlay, Some(Overlay::PalettePicker)) {
                    self.view.overlay = None;
                    self.view.palette_picker = None;
                } else if self.view.overlay.is_some() {
                    self.view.overlay = None;
                    self.view.limit_draft = None;
                    self.view.axis_draft = None;
                    self.view.view_bounds_draft = None;
                } else if self.view.help_visible {
                    self.view.help_visible = false;
                }
                None
            }
            Command::PreviousFile | Command::NextFile => None,
            Command::SetBounds(_) | Command::Resize { .. } => None,
            Command::SelectVariable(index) => {
                if self.view.variable_search_active {
                    let visible =
                        crate::ui::sidebar::filter_variables(&self.variables, &self.variable_query);
                    if visible.is_empty() {
                        return None;
                    }
                    let current = self
                        .view
                        .variable_browser_index
                        .min(visible.len().saturating_sub(1));
                    let delta = if index == 0 { -1 } else { 1 };
                    self.view.variable_browser_index = current
                        .saturating_add_signed(delta)
                        .min(visible.len().saturating_sub(1));
                    return None;
                }
                if matches!(self.view.overlay, Some(Overlay::CommandPalette)) {
                    return self.reduce(Command::PaletteMove(if index == 0 { -1 } else { 1 }));
                }
                if matches!(self.view.overlay, Some(Overlay::Axis)) {
                    return self.reduce(Command::CycleAxis(if index == 0 { -1 } else { 1 }));
                }
                if matches!(self.view.overlay, Some(Overlay::Plot)) {
                    return self.reduce(Command::CyclePlotAxis(if index == 0 { -1 } else { 1 }));
                }
                let visible =
                    crate::ui::sidebar::filter_variables(&self.variables, &self.variable_query);
                let target = if let Some(selected) = self.view.selected_variable.as_deref() {
                    if let Some(current) = visible
                        .iter()
                        .position(|variable| variable.name == selected)
                    {
                        if index == 0 {
                            current.saturating_sub(1)
                        } else {
                            (current + 1).min(visible.len().saturating_sub(1))
                        }
                    } else {
                        index.min(visible.len().saturating_sub(1))
                    }
                } else {
                    index.min(visible.len().saturating_sub(1))
                };
                self.select_variable(visible.get(target)?.name.clone())
            }
            Command::SelectVariableAt(target) => {
                let visible =
                    crate::ui::sidebar::filter_variables(&self.variables, &self.variable_query);
                self.select_variable(visible.get(target)?.name.clone())
            }
            Command::MoveTime(delta) => {
                if matches!(self.view.overlay, Some(Overlay::CommandPalette)) {
                    return self.reduce(Command::PaletteMove(delta));
                }
                if matches!(self.view.overlay, Some(Overlay::Plot)) {
                    return self.reduce(Command::CyclePlotAxis(delta));
                }
                self.view.time_index =
                    bounded_index(self.view.time_index, delta, self.view.time_length);
                None
            }
            Command::TogglePlayback => {
                self.view.playing = !self.view.playing;
                None
            }
            Command::IncreasePlaybackSpeed => {
                self.view.playback_speed = (self.view.playback_speed * 2.0).min(16.0);
                None
            }
            Command::DecreasePlaybackSpeed => {
                self.view.playback_speed = (self.view.playback_speed / 2.0).max(0.25);
                None
            }
            Command::TickPlayback => {
                if self.view.playing && self.view.time_length > 0 {
                    self.view.time_index = (self.view.time_index + 1) % self.view.time_length;
                }
                None
            }
            Command::SetTime(index) => {
                self.view.time_index = index.min(self.view.time_length.saturating_sub(1));
                None
            }
            Command::MoveDepth(delta) => {
                self.view.depth_index =
                    bounded_index(self.view.depth_index, delta, self.view.depth_length);
                self.view.depth_cursor = self.view.depth_index;
                None
            }
            Command::SetDepth(index) => {
                self.view.depth_index = index.min(self.view.depth_length.saturating_sub(1));
                self.view.depth_cursor = self.view.depth_index;
                None
            }
            Command::MoveDepthCursor(delta) => {
                self.view.depth_cursor =
                    bounded_index(self.view.depth_cursor, delta, self.view.depth_length);
                None
            }
            Command::ApplyDepthCursor => {
                let cursor = self.view.depth_cursor;
                self.reduce(Command::SetDepth(cursor))
            }
            Command::CycleFixedDimension(delta) => {
                self.view.focused_fixed_dimension = bounded_index(
                    self.view.focused_fixed_dimension,
                    delta,
                    self.view.fixed_dimensions.len(),
                );
                None
            }
            Command::MoveFixedDimension(delta) => {
                if let Some(dimension) = self
                    .view
                    .fixed_dimensions
                    .get_mut(self.view.focused_fixed_dimension)
                {
                    dimension.index = bounded_index(dimension.index, delta, dimension.length);
                }
                None
            }
            Command::ToggleSidebarFocus => {
                self.view.sidebar_focused = !self.view.sidebar_focused;
                if self.view.sidebar_focused {
                    self.view.depth_cursor = self.view.depth_index;
                }
                None
            }
            Command::PointerScroll { .. } => None,
            Command::ToggleHelp => {
                self.view.help_visible = !self.view.help_visible;
                None
            }
            Command::UpdateVariableQuery(query) => {
                self.variable_query = query;
                self.view.variable_browser_index = 0;
                None
            }
            _ => unreachable!("navigation reducer received unrelated command"),
        }
    }

    fn reduce_display(&mut self, command: Command) -> Option<Effect> {
        match command {
            Command::CyclePalette => {
                if self.view.palette_catalog.is_empty() {
                    self.view.palette = self.view.palette.clone().next();
                } else {
                    let reversed = self.view.palette.is_reversed();
                    let lookup_palette = if reversed {
                        self.view.palette.clone().toggle_reversed()
                    } else {
                        self.view.palette.clone()
                    };
                    let current = self
                        .view
                        .palette_catalog
                        .iter()
                        .position(|palette| palette == &lookup_palette)
                        .unwrap_or(0);
                    let next = (current + 1) % self.view.palette_catalog.len();
                    self.view.palette = if reversed {
                        self.view.palette_catalog[next].clone().toggle_reversed()
                    } else {
                        self.view.palette_catalog[next].clone()
                    };
                }
                None
            }
            Command::OpenPalettePicker => {
                self.view.help_visible = false;
                self.view.palette_picker = Some(PalettePickerState {
                    focused_palette: self.view.palette.clone(),
                    query: String::new(),
                });
                self.view.overlay = Some(Overlay::PalettePicker);
                None
            }
            Command::MovePalettePicker(delta) => {
                let picker = self.view.palette_picker.as_mut()?;
                if self.view.palette_catalog.is_empty() {
                    picker.focused_palette = picker.focused_palette.clone().next();
                    return None;
                }
                let matches = palette_catalog_matches(&self.view.palette_catalog, &picker.query);
                if matches.is_empty() {
                    return None;
                }
                let reversed = picker.focused_palette.is_reversed();
                let lookup_palette = if reversed {
                    picker.focused_palette.clone().toggle_reversed()
                } else {
                    picker.focused_palette.clone()
                };
                let current = matches
                    .iter()
                    .position(|&index| self.view.palette_catalog[index] == lookup_palette)
                    .unwrap_or(0);
                let next = bounded_index(current, delta, matches.len());
                let next_palette = &self.view.palette_catalog[matches[next]];
                picker.focused_palette = if reversed {
                    next_palette.clone().toggle_reversed()
                } else {
                    next_palette.clone()
                };
                None
            }
            Command::CommitPalettePicker => {
                if let Some(picker) = self.view.palette_picker.take() {
                    self.view.palette = picker.focused_palette;
                }
                if matches!(self.view.overlay, Some(Overlay::PalettePicker)) {
                    self.view.overlay = None;
                }
                None
            }
            Command::TogglePalettePickerReverse => {
                if let Some(picker) = self.view.palette_picker.as_mut() {
                    picker.focused_palette = picker.focused_palette.clone().toggle_reversed();
                }
                None
            }
            Command::CancelPalettePicker => {
                self.view.palette_picker = None;
                if matches!(self.view.overlay, Some(Overlay::PalettePicker)) {
                    self.view.overlay = None;
                }
                None
            }
            Command::TogglePaletteReverse => {
                self.view.palette = self.view.palette.clone().toggle_reversed();
                None
            }
            Command::ToggleVerticalFlip => {
                self.view.flip_vertical = !self.view.flip_vertical;
                if let Some(slice) = self.view.slice.as_mut() {
                    slice.flip_vertical = self.view.flip_vertical;
                }
                self.view.hover_point = None;
                self.view.status = if self.view.flip_vertical {
                    "vertical display flipped".into()
                } else {
                    "vertical display restored".into()
                };
                None
            }
            Command::CycleImageFilter => None,
            Command::ExportCurrent => None,
            Command::AutomaticLimits => {
                self.view.limits_manual = false;
                self.view.limits = if self.view.scale_mode == ScaleMode::Log {
                    if self.view.is_diff {
                        self.view.slice.as_ref().and_then(absolute_slice_limits)
                    } else {
                        self.view.slice.as_ref().and_then(positive_slice_limits)
                    }
                } else {
                    self.view
                        .slice
                        .as_ref()
                        .and_then(|slice| slice.statistics.map(|s| (s.min, s.max)))
                };
                None
            }
            Command::ManualLimits { min, max } => {
                self.apply_manual_limits(min, max);
                None
            }
            Command::OpenLimits => {
                let limits = self
                    .view
                    .limits
                    .or_else(|| {
                        self.view
                            .slice
                            .as_ref()
                            .and_then(|slice| slice.statistics.map(|s| (s.min, s.max)))
                    })
                    .unwrap_or((0.0, 1.0));
                self.view.limit_draft = Some(LimitDraft {
                    min: limits.0.to_string(),
                    max: limits.1.to_string(),
                    active: LimitField::Min,
                    replace_active: true,
                });
                self.view.overlay = Some(Overlay::Limits);
                None
            }
            Command::OpenFilter => {
                let range = self
                    .view
                    .filter_range
                    .or_else(|| {
                        self.view
                            .slice
                            .as_ref()
                            .and_then(|slice| slice.statistics.map(|s| (s.min, s.max)))
                    })
                    .unwrap_or((0.0, 1.0));
                self.view.limit_draft = Some(LimitDraft {
                    min: range.0.to_string(),
                    max: range.1.to_string(),
                    active: LimitField::Min,
                    replace_active: true,
                });
                self.view.overlay = Some(Overlay::Filter);
                None
            }
            Command::ClearFilter => {
                self.view.filter_range = None;
                self.view.limit_draft = None;
                if matches!(self.view.overlay, Some(Overlay::Filter)) {
                    self.view.overlay = None;
                }
                None
            }
            Command::ResetVariableView => {
                self.view.time_index = 0;
                self.view.depth_index = 0;
                self.view.depth_cursor = 0;
                self.view.playing = false;
                self.view.playback_speed = 1.0;
                self.view.palette = Palette::Viridis;
                self.view.palette_query.clear();
                self.view.palette_index = 0;
                self.view.limits = None;
                self.view.global_limits = None;
                self.view.limits_manual = false;
                self.view.filter_range = None;
                self.view.limit_draft = None;
                self.view.axis_draft = None;
                self.view.scale_mode = ScaleMode::Linear;
                self.view.color_scale_scope = ColorScaleScope::CurrentView;
                self.view.zoom_bounds = None;
                self.view.zoom_approximation = None;
                self.view.drag = None;
                self.view.grid_mode = GridMode::Logical;
                self.view.show_land_borders = false;
                self.view.fixed_dimensions.iter_mut().for_each(|dimension| {
                    dimension.index = 0;
                });
                self.view.focused_fixed_dimension = 0;
                if self.view.axis_options.len() >= 2 {
                    let (x, y) = default_axes(&self.view.axis_options);
                    self.view.x_axis = Some(x);
                    self.view.y_axis = Some(y);
                } else {
                    self.view.x_axis = None;
                    self.view.y_axis = None;
                }
                self.view.selected_point = None;
                self.view.selected_points.clear();
                self.view.selected_coordinates = PointCoordinates::default();
                self.view.hover_point = None;
                self.view.cursor = None;
                self.view.sidebar_focused = false;
                self.view.time_series.clear();
                self.view.time_series_labels.clear();
                self.view.plot_series.clear();
                self.view.plot_draft = PlotDraft::default();
                self.view.palette_picker = None;
                self.view.overlay = None;
                self.view.help_visible = false;
                None
            }
            Command::OpenCommandPalette => {
                self.view.help_visible = false;
                self.view.palette_query.clear();
                self.view.palette_index = 0;
                self.view.overlay = Some(Overlay::CommandPalette);
                None
            }
            Command::OpenViewBounds => {
                self.view.help_visible = false;
                self.view.view_bounds_draft = Some(ViewBoundsDraft {
                    fields: std::array::from_fn(|_| String::new()),
                    active: 0,
                    replace_active: true,
                    error: None,
                });
                self.view.overlay = Some(Overlay::ViewBounds);
                None
            }
            _ => unreachable!("display reducer received unrelated command"),
        }
    }

    fn reduce_plot(&mut self, command: Command) -> Option<Effect> {
        match command {
            Command::OpenPlot => {
                if matches!(self.view.overlay, Some(Overlay::CommandPalette)) {
                    if self.view.palette_query.len() < 64 {
                        self.view.palette_query.push('p');
                        self.view.palette_index = 0;
                    }
                    return None;
                }
                self.view.help_visible = false;
                if self.view.selected_point.is_none()
                    && let Some(point) = self.view.hover_point.as_ref()
                {
                    self.view.selected_point = Some((point.row, point.col));
                    self.view.selected_points = vec![(point.row, point.col)];
                    self.view.selected_coordinates = PointCoordinates {
                        latitude: point.latitude,
                        longitude: point.longitude,
                    };
                }
                self.view.plot_draft = PlotDraft::default();
                self.view.overlay = Some(Overlay::Plot);
                None
            }
            Command::SetPlotKind(kind) => {
                if matches!(self.view.overlay, Some(Overlay::CommandPalette)) {
                    let character = match kind {
                        PlotKind::TimeSeries => 't',
                        PlotKind::Scatter => 'd',
                        PlotKind::Histogram => 'h',
                        PlotKind::Cdf => 'k',
                        PlotKind::VerticalProfile => 'u',
                    };
                    if self.view.palette_query.len() < 64 {
                        self.view.palette_query.push(character);
                        self.view.palette_index = 0;
                    }
                    return None;
                }
                self.view.plot_draft.kind = kind;
                self.view.plot_draft.x_axis = match kind {
                    PlotKind::TimeSeries | PlotKind::Scatter => PlotXAxis::ValidTime,
                    PlotKind::Histogram | PlotKind::Cdf => PlotXAxis::Value,
                    PlotKind::VerticalProfile => self
                        .view
                        .axis_options
                        .iter()
                        .enumerate()
                        .find(|(_, name)| is_vertical_dimension(name))
                        .map_or(PlotXAxis::ValidTime, |(index, _)| {
                            PlotXAxis::Dimension(index)
                        }),
                };
                self.view.plot_draft.y_axis = match kind {
                    PlotKind::TimeSeries | PlotKind::Scatter => PlotYAxis::Value,
                    PlotKind::Histogram => PlotYAxis::Frequency,
                    PlotKind::Cdf => PlotYAxis::Density,
                    PlotKind::VerticalProfile => PlotYAxis::Value,
                };
                None
            }
            Command::CyclePlotAxis(delta) => {
                let draft = &mut self.view.plot_draft;
                match (draft.kind, draft.active) {
                    (
                        PlotKind::TimeSeries | PlotKind::Scatter | PlotKind::VerticalProfile,
                        PlotAxisField::X,
                    ) => {
                        let has_point = !self.view.selected_points.is_empty()
                            || self.view.selected_point.is_some();
                        let axes = plot_axis_options(&self.view.axis_options, has_point);
                        let current = axes
                            .iter()
                            .position(|axis| *axis == draft.x_axis)
                            .unwrap_or(0);
                        let next = (current as isize + delta.signum())
                            .rem_euclid(axes.len() as isize)
                            as usize;
                        draft.x_axis = axes[next];
                    }
                    (PlotKind::Histogram, PlotAxisField::Y) => {
                        draft.y_axis = match (draft.y_axis, delta.signum()) {
                            (PlotYAxis::Frequency, 1) => PlotYAxis::Density,
                            (PlotYAxis::Density, -1) => PlotYAxis::Frequency,
                            (PlotYAxis::Density, 1) => PlotYAxis::Frequency,
                            (PlotYAxis::Frequency, -1) => PlotYAxis::Density,
                            (current, _) => current,
                        };
                    }
                    _ => {}
                }
                None
            }
            Command::FocusPlotAxis(field) => {
                if matches!(self.view.overlay, Some(Overlay::Plot)) {
                    self.view.plot_draft.active = field;
                }
                None
            }
            _ => unreachable!("plot reducer received unrelated command"),
        }
    }

    fn reduce_text_input(&mut self, command: Command) -> Option<Effect> {
        match command {
            Command::OpenVariableSearch => {
                self.view.help_visible = false;
                self.view.variable_search_active = true;
                self.view.variable_browser_index =
                    crate::ui::sidebar::filter_variables(&self.variables, "")
                        .iter()
                        .position(|variable| {
                            self.view.selected_variable.as_deref() == Some(variable.name.as_str())
                        })
                        .unwrap_or(0);
                self.view.status =
                    "browse variables: type to filter, Enter loads the selected field, Esc closes"
                        .into();
                None
            }
            Command::SubmitVariableSearch => {
                self.view.variable_search_active = false;
                let visible =
                    crate::ui::sidebar::filter_variables(&self.variables, &self.variable_query);
                let target = self
                    .view
                    .variable_browser_index
                    .min(visible.len().saturating_sub(1));
                if let Some(variable) = visible.get(target) {
                    self.select_variable(variable.name.clone())
                } else {
                    self.view.status = "no matching variables".into();
                    None
                }
            }
            Command::ExecuteCommandPalette => {
                if !matches!(self.view.overlay, Some(Overlay::CommandPalette)) {
                    return None;
                }
                let choices = palette_matches(&self.view.palette_query);
                let &choice = choices.get(self.view.palette_index)?;
                self.view.overlay = None;
                self.view.palette_query.clear();
                self.view.palette_index = 0;
                self.reduce(palette_command(choice))
            }
            Command::ExecutePaletteChoice(index) => {
                if !matches!(self.view.overlay, Some(Overlay::CommandPalette)) {
                    return None;
                }
                let choices = palette_matches(&self.view.palette_query);
                let &choice = choices.get(index)?;
                self.view.overlay = None;
                self.view.palette_query.clear();
                self.view.palette_index = 0;
                self.reduce(palette_command(choice))
            }
            Command::InputChar(character) => {
                if matches!(self.view.overlay, Some(Overlay::CommandPalette)) {
                    if !character.is_control() && self.view.palette_query.len() < 64 {
                        self.view.palette_query.push(character);
                        self.view.palette_index = 0;
                    }
                } else if matches!(self.view.overlay, Some(Overlay::Formula)) {
                    if !character.is_control() && self.view.formula_draft.len() < 256 {
                        self.view.formula_draft.push(character);
                        self.view.formula_index = None;
                    }
                } else if matches!(self.view.overlay, Some(Overlay::PalettePicker))
                    && (character.is_ascii_alphanumeric() || matches!(character, '_' | '-' | ' '))
                    && let Some(picker) = self.view.palette_picker.as_mut()
                    && picker.query.len() < 64
                {
                    picker.query.push(character);
                    if let Some(index) =
                        palette_catalog_matches(&self.view.palette_catalog, &picker.query).first()
                    {
                        let reversed = picker.focused_palette.is_reversed();
                        picker.focused_palette = if reversed {
                            self.view.palette_catalog[*index].clone().toggle_reversed()
                        } else {
                            self.view.palette_catalog[*index].clone()
                        };
                    }
                } else if self.view.variable_search_active
                    && (character.is_ascii_alphanumeric() || matches!(character, '_' | '-' | '.'))
                {
                    if self.variable_query.len() < 64 {
                        self.variable_query.push(character);
                        self.view.variable_browser_index = 0;
                    }
                } else if matches!(self.view.overlay, Some(Overlay::Axis))
                    && let Some(draft) = self.view.axis_draft.as_mut()
                    && (character.is_ascii_alphanumeric() || matches!(character, '_' | '-'))
                {
                    let target = match draft.active {
                        AxisField::X => &mut draft.x,
                        AxisField::Y => &mut draft.y,
                    };
                    if draft.replace_active {
                        target.clear();
                        draft.replace_active = false;
                    }
                    if target.len() < 64 {
                        target.push(character);
                    }
                } else if matches!(self.view.overlay, Some(Overlay::Limits | Overlay::Filter))
                    && let Some(draft) = self.view.limit_draft.as_mut()
                    && (character.is_ascii_digit()
                        || matches!(character, '-' | '+' | '.' | 'e' | 'E'))
                {
                    let target = match draft.active {
                        LimitField::Min => &mut draft.min,
                        LimitField::Max => &mut draft.max,
                    };
                    if draft.replace_active {
                        target.clear();
                        draft.replace_active = false;
                    }
                    if target.len() < 32 {
                        target.push(character);
                    }
                } else if matches!(self.view.overlay, Some(Overlay::ViewBounds))
                    && let Some(draft) = self.view.view_bounds_draft.as_mut()
                    && (character.is_ascii_digit()
                        || character.is_whitespace()
                        || matches!(character, '-' | '+' | '.' | 'e' | 'E'))
                {
                    let target = &mut draft.fields[draft.active];
                    if draft.replace_active {
                        target.clear();
                        draft.replace_active = false;
                    }
                    if target.len() < 32 {
                        target.push(character);
                    }
                    draft.error = None;
                }
                None
            }
            Command::DeleteInput => {
                if matches!(self.view.overlay, Some(Overlay::CommandPalette)) {
                    self.view.palette_query.pop();
                    self.view.palette_index = 0;
                } else if matches!(self.view.overlay, Some(Overlay::Formula)) {
                    self.view.formula_draft.pop();
                    self.view.formula_index = None;
                } else if matches!(self.view.overlay, Some(Overlay::PalettePicker))
                    && let Some(picker) = self.view.palette_picker.as_mut()
                {
                    picker.query.pop();
                    if let Some(index) =
                        palette_catalog_matches(&self.view.palette_catalog, &picker.query).first()
                    {
                        let reversed = picker.focused_palette.is_reversed();
                        picker.focused_palette = if reversed {
                            self.view.palette_catalog[*index].clone().toggle_reversed()
                        } else {
                            self.view.palette_catalog[*index].clone()
                        };
                    }
                } else if self.view.variable_search_active {
                    self.variable_query.pop();
                    self.view.variable_browser_index = 0;
                } else if matches!(self.view.overlay, Some(Overlay::Axis))
                    && let Some(draft) = self.view.axis_draft.as_mut()
                {
                    let target = match draft.active {
                        AxisField::X => &mut draft.x,
                        AxisField::Y => &mut draft.y,
                    };
                    if draft.replace_active {
                        target.clear();
                        draft.replace_active = false;
                    } else {
                        target.pop();
                    }
                } else if matches!(self.view.overlay, Some(Overlay::Limits | Overlay::Filter))
                    && let Some(draft) = self.view.limit_draft.as_mut()
                {
                    let target = match draft.active {
                        LimitField::Min => &mut draft.min,
                        LimitField::Max => &mut draft.max,
                    };
                    if draft.replace_active {
                        target.clear();
                        draft.replace_active = false;
                    } else {
                        target.pop();
                    }
                } else if matches!(self.view.overlay, Some(Overlay::ViewBounds))
                    && let Some(draft) = self.view.view_bounds_draft.as_mut()
                {
                    let target = &mut draft.fields[draft.active];
                    if draft.replace_active {
                        target.clear();
                        draft.replace_active = false;
                    } else {
                        target.pop();
                    }
                    draft.error = None;
                }
                None
            }
            Command::NextLimitField => {
                if matches!(self.view.overlay, Some(Overlay::CommandPalette)) {
                    return self.reduce(Command::PaletteMove(1));
                }
                if matches!(self.view.overlay, Some(Overlay::Axis))
                    && let Some(draft) = self.view.axis_draft.as_mut()
                {
                    draft.active = match draft.active {
                        AxisField::X => AxisField::Y,
                        AxisField::Y => AxisField::X,
                    };
                    draft.replace_active = true;
                    return None;
                }
                if matches!(self.view.overlay, Some(Overlay::ViewBounds))
                    && let Some(draft) = self.view.view_bounds_draft.as_mut()
                {
                    draft.active = (draft.active + 1) % 4;
                    draft.replace_active = true;
                    return None;
                }
                if matches!(self.view.overlay, Some(Overlay::Plot)) {
                    self.view.plot_draft.active = match self.view.plot_draft.active {
                        PlotAxisField::X => PlotAxisField::Y,
                        PlotAxisField::Y => PlotAxisField::X,
                    };
                    return None;
                }
                if let Some(draft) = self.view.limit_draft.as_mut()
                    && matches!(self.view.overlay, Some(Overlay::Limits | Overlay::Filter))
                {
                    draft.active = match draft.active {
                        LimitField::Min => LimitField::Max,
                        LimitField::Max => LimitField::Min,
                    };
                    draft.replace_active = true;
                }
                None
            }
            Command::FocusLimitField(field) => {
                if let Some(draft) = self.view.limit_draft.as_mut()
                    && matches!(self.view.overlay, Some(Overlay::Limits | Overlay::Filter))
                {
                    draft.active = field;
                    draft.replace_active = true;
                }
                None
            }
            Command::FocusAxisField(field) => {
                if let Some(draft) = self.view.axis_draft.as_mut()
                    && matches!(self.view.overlay, Some(Overlay::Axis))
                {
                    draft.active = field;
                    draft.replace_active = true;
                }
                None
            }
            Command::ApplyViewBounds => {
                if !matches!(self.view.overlay, Some(Overlay::ViewBounds)) {
                    return None;
                }
                let draft = self.view.view_bounds_draft.as_ref()?;
                let parsed = draft
                    .fields
                    .iter()
                    .map(|value| value.trim().parse::<f64>())
                    .collect::<std::result::Result<Vec<_>, _>>()
                    .map_err(|_| "all four bounds must be valid finite numbers".to_string());
                let bounds = parsed.and_then(|values| {
                    let bounds = NumericBounds {
                        min_x: values[0],
                        max_x: values[1],
                        min_y: values[2],
                        max_y: values[3],
                    };
                    bounds.validate().map_err(|error| error.to_string())
                });
                let bounds = match bounds {
                    Ok(bounds) => bounds,
                    Err(error) => {
                        if let Some(draft) = self.view.view_bounds_draft.as_mut() {
                            draft.error = Some(error.clone());
                        }
                        self.view.status = error;
                        return None;
                    }
                };
                let (Some(variable), Some(x_axis), Some(y_axis)) = (
                    self.view.selected_variable.clone(),
                    self.view.x_axis.clone(),
                    self.view.y_axis.clone(),
                ) else {
                    if let Some(draft) = self.view.view_bounds_draft.as_mut() {
                        draft.error = Some("the selected variable has no x/y axes".into());
                    }
                    return None;
                };
                self.view.bounds_generation =
                    Generation(self.view.bounds_generation.0.saturating_add(1));
                self.view.status = "resolving view bounds…".into();
                Some(Effect::ResolveViewBounds {
                    generation: self.view.bounds_generation,
                    variable,
                    x_axis,
                    y_axis,
                    bounds,
                })
            }
            Command::CancelViewBounds => {
                self.view.bounds_generation =
                    Generation(self.view.bounds_generation.0.saturating_add(1));
                self.view.view_bounds_draft = None;
                if matches!(self.view.overlay, Some(Overlay::ViewBounds)) {
                    self.view.overlay = None;
                }
                None
            }
            _ => unreachable!("text-input reducer received unrelated command"),
        }
    }

    fn reduce_viewport(&mut self, command: Command) -> Option<Effect> {
        match command {
            Command::Zoom(bounds) => {
                self.view.zoom_bounds = Some(bounds);
                self.view.zoom_approximation = None;
                self.view.drag = None;
                None
            }
            Command::ResetZoom => {
                self.view.zoom_bounds = None;
                self.view.zoom_approximation = None;
                self.view.drag = None;
                None
            }
            Command::BeginDrag { x, y, zoom } => {
                self.view.drag = Some(crate::events::mouse::DragState {
                    start: (x, y),
                    current: (x, y),
                    zoom,
                });
                None
            }
            Command::UpdateDrag { x, y } => {
                if let Some(drag) = self.view.drag.as_mut() {
                    drag.current = (x, y);
                }
                None
            }
            Command::CancelDrag => {
                self.view.drag = None;
                None
            }
            Command::Pan { rows, cols } => {
                self.view.drag = None;
                let full = self
                    .view
                    .full_bounds
                    .or_else(|| self.view.slice.as_ref().map(|slice| slice.source_bounds))?;
                let current = self.view.zoom_bounds.unwrap_or(full);
                let row_span = current.row_end - current.row_start;
                let col_span = current.col_end - current.col_start;
                let max_row_start = full.row_end.saturating_sub(row_span);
                let max_col_start = full.col_end.saturating_sub(col_span);
                let row_start = current
                    .row_start
                    .saturating_add_signed(rows)
                    .clamp(full.row_start, max_row_start);
                let col_start = current
                    .col_start
                    .saturating_add_signed(cols)
                    .clamp(full.col_start, max_col_start);
                self.view.zoom_bounds = Bounds::new(
                    row_start,
                    row_start + row_span,
                    col_start,
                    col_start + col_span,
                )
                .ok();
                None
            }
            _ => unreachable!("viewport reducer received unrelated command"),
        }
    }

    fn reduce_axes_and_points(&mut self, command: Command) -> Option<Effect> {
        match command {
            Command::OpenAxisOverlay => {
                let (x, y) = default_axes(&self.view.axis_options);
                self.view.axis_draft = Some(AxisDraft {
                    x: self.view.x_axis.clone().unwrap_or(x),
                    y: self.view.y_axis.clone().unwrap_or(y),
                    active: AxisField::X,
                    replace_active: true,
                });
                self.view.overlay = Some(Overlay::Axis);
                None
            }
            Command::CycleAxis(delta) => {
                let options = &self.view.axis_options;
                if options.is_empty() {
                    return None;
                }
                let draft = self.view.axis_draft.as_mut()?;
                let active = draft.active;
                let current_name = match active {
                    AxisField::X => draft.x.clone(),
                    AxisField::Y => draft.y.clone(),
                };
                let current = options
                    .iter()
                    .position(|option| option.eq_ignore_ascii_case(&current_name))
                    .unwrap_or(0);
                let next = current
                    .saturating_add_signed(delta)
                    .min(options.len().saturating_sub(1));
                let candidate = options[next].clone();
                let other = match active {
                    AxisField::X => draft.y.clone(),
                    AxisField::Y => draft.x.clone(),
                };
                if !candidate.eq_ignore_ascii_case(&other) {
                    match active {
                        AxisField::X => draft.x = candidate,
                        AxisField::Y => draft.y = candidate,
                    }
                    draft.replace_active = false;
                }
                None
            }
            Command::ApplyLimitDraft => {
                if !matches!(self.view.overlay, Some(Overlay::Limits | Overlay::Filter)) {
                    return None;
                }
                let draft = self.view.limit_draft.clone()?;
                let min = draft.min.parse::<f64>();
                let max = draft.max.parse::<f64>();
                match (min, max) {
                    (Ok(min), Ok(max)) if self.view.overlay == Some(Overlay::Filter) => {
                        self.apply_filter(min, max)
                    }
                    (Ok(min), Ok(max)) => self.apply_manual_limits(min, max),
                    _ => self.view.status = "limits must be valid numbers".into(),
                }
                None
            }
            Command::ActivatePoint => {
                if matches!(self.view.overlay, Some(Overlay::CommandPalette)) {
                    return self.reduce(Command::ExecuteCommandPalette);
                }
                if matches!(self.view.overlay, Some(Overlay::Formula)) {
                    return self.reduce(Command::SubmitFormula);
                }
                if matches!(self.view.overlay, Some(Overlay::Axis)) {
                    let draft = self.view.axis_draft.clone()?;
                    return self.reduce(Command::SetAxes {
                        x: draft.x,
                        y: draft.y,
                    });
                }
                if matches!(self.view.overlay, Some(Overlay::Plot)) {
                    return None;
                }
                if matches!(self.view.overlay, Some(Overlay::Limits | Overlay::Filter)) {
                    return self.reduce(Command::ApplyLimitDraft);
                }
                if self.view.selected_point.is_none()
                    && let Some(point) = self.view.hover_point.as_ref()
                {
                    self.view.selected_point = Some((point.row, point.col));
                    self.view.selected_points = vec![(point.row, point.col)];
                    self.view.selected_coordinates = PointCoordinates {
                        latitude: point.latitude,
                        longitude: point.longitude,
                    };
                }
                self.view.plot_draft = PlotDraft::default();
                self.view.overlay = Some(Overlay::Plot);
                None
            }
            Command::Pointer { x, y } => {
                self.view.cursor = Some((x, y));
                None
            }
            Command::HoverPoint {
                x,
                y,
                row,
                col,
                value,
            } => {
                self.view.cursor = Some((x, y));
                self.view.hover_point = Some(MapPoint {
                    x,
                    y,
                    row,
                    col,
                    value,
                    latitude: None,
                    longitude: None,
                });
                None
            }
            Command::ClearHover => {
                self.view.hover_point = None;
                None
            }
            Command::SelectPoint { row, col } => {
                self.view.drag = None;
                self.view.selected_point = Some((row, col));
                self.view.selected_points = vec![(row, col)];
                self.view.selected_coordinates = PointCoordinates::default();
                self.view.time_series.clear();
                self.view.time_series_labels.clear();
                self.view.plot_series.clear();
                self.view.status =
                    format!("point selected: row {row}  col {col}  press Enter for plot choices");
                None
            }
            Command::TogglePointSelection => {
                let Some(point) = self
                    .view
                    .hover_point
                    .as_ref()
                    .map(|point| (point.row, point.col))
                else {
                    self.view.status = "hover a map point before toggling its selection".into();
                    return None;
                };
                if let Some(index) = self
                    .view
                    .selected_points
                    .iter()
                    .position(|item| *item == point)
                {
                    self.view.selected_points.remove(index);
                } else {
                    self.view.selected_points.push(point);
                }
                self.view.selected_point = self.view.selected_points.last().copied();
                if self.view.selected_points.is_empty() {
                    self.view.plot_draft.x_axis = PlotXAxis::ValidTime;
                }
                self.view.selected_coordinates = PointCoordinates::default();
                self.view.time_series.clear();
                self.view.time_series_labels.clear();
                self.view.plot_series.clear();
                self.view.status = if self.view.selected_points.is_empty() {
                    "no points selected; hover a point and press m to add one".into()
                } else {
                    format!(
                        "{} point(s) selected; press Enter for plot choices",
                        self.view.selected_points.len()
                    )
                };
                None
            }
            Command::MouseClick { .. } => None,
            Command::MouseRelease { .. } => None,
            _ => unreachable!("axes-and-points reducer received unrelated command"),
        }
    }

    fn reduce_commands(&mut self, command: Command) -> Option<Effect> {
        match command {
            Command::PaletteMove(delta) => {
                if matches!(self.view.overlay, Some(Overlay::CommandPalette)) {
                    let length = palette_matches(&self.view.palette_query).len();
                    if length > 0 {
                        self.view.palette_index =
                            bounded_index(self.view.palette_index, delta, length);
                    }
                }
                None
            }
            Command::SetAxes { x, y } => {
                if x.eq_ignore_ascii_case(&y) {
                    self.view.status = "X and Y axes must be distinct".into();
                } else if x.trim().is_empty() || y.trim().is_empty() {
                    self.view.status = "X and Y axes cannot be empty".into();
                } else if !self.view.axis_options.is_empty()
                    && (!self
                        .view
                        .axis_options
                        .iter()
                        .any(|axis| axis.eq_ignore_ascii_case(&x))
                        || !self
                            .view
                            .axis_options
                            .iter()
                            .any(|axis| axis.eq_ignore_ascii_case(&y)))
                {
                    self.view.status = "axes must be dimensions of the selected variable".into();
                } else {
                    let swap = axis_pair_is_reversed(
                        &x,
                        &y,
                        self.view.x_axis.as_deref(),
                        self.view.y_axis.as_deref(),
                    );
                    self.view.x_axis = Some(x);
                    self.view.y_axis = Some(y);
                    self.view.axis_draft = None;
                    self.view.overlay = None;
                    self.view.hover_point = None;
                    self.view.selected_point = None;
                    self.view.selected_points.clear();
                    self.view.selected_coordinates = PointCoordinates::default();
                    self.view.time_series.clear();
                    self.view.time_series_labels.clear();
                    self.view.plot_series.clear();
                    self.view.zoom_bounds = None;
                    self.view.full_bounds = None;
                    if swap && let Some(slice) = self.view.slice.take() {
                        match slice.permuted_axes() {
                            Ok(permuted) => self.set_slice(permuted),
                            Err(error) => self.view.status = error.to_string(),
                        }
                    }
                }
                None
            }
            Command::ToggleGridMode => {
                self.view.grid_mode = match self.view.grid_mode {
                    GridMode::Logical => GridMode::Projected,
                    GridMode::Projected => GridMode::Logical,
                };
                None
            }
            Command::ToggleLandBorders => {
                self.view.show_land_borders = !self.view.show_land_borders;
                None
            }
            Command::ToggleMapTiles => {
                if self.view.tiles.enabled {
                    self.view.tiles.enabled = false;
                    self.view.status = "map tiles off".into();
                } else if self.view.tiles.consent {
                    self.view.tiles.enabled = true;
                    self.view.status = "map tiles on".into();
                } else {
                    self.view.overlay = Some(Overlay::TileConsent);
                }
                None
            }
            Command::ConfirmTileConsent => {
                self.view.overlay = None;
                self.view.tiles.consent = true;
                self.view.tiles.enabled = true;
                self.view.status = "map tiles on".into();
                None
            }
            Command::CycleTilePreset => {
                let key_present = crate::render::tiles::credentials::key_for(
                    crate::render::tiles::preset::PresetId::MapTilerBasic,
                )
                .is_some();
                let available: Vec<_> = crate::render::tiles::preset::PresetId::ALL
                    .into_iter()
                    .filter(|preset| {
                        preset.availability(key_present)
                            == crate::render::tiles::preset::Availability::Available
                    })
                    .collect();
                if let Some(position) = available
                    .iter()
                    .position(|preset| *preset == self.view.tiles.preset)
                {
                    self.view.tiles.preset = available[(position + 1) % available.len()];
                    tile_preset_status(&mut self.view);
                }
                None
            }
            Command::OpenTilePreset => {
                self.view.overlay = Some(Overlay::TilePreset);
                self.view.tiles.preset_index = crate::render::tiles::preset::PresetId::ALL
                    .iter()
                    .position(|preset| *preset == self.view.tiles.preset)
                    .unwrap_or(0);
                None
            }
            Command::MoveTilePreset(direction) => {
                let count = crate::render::tiles::preset::PresetId::ALL.len() as isize;
                let index = self.view.tiles.preset_index as isize + direction;
                self.view.tiles.preset_index = index.rem_euclid(count) as usize;
                None
            }
            Command::CommitTilePreset => {
                let preset =
                    crate::render::tiles::preset::PresetId::ALL[self.view.tiles.preset_index];
                let key_present = crate::render::tiles::credentials::key_for(
                    crate::render::tiles::preset::PresetId::MapTilerBasic,
                )
                .is_some();
                self.view.overlay = None;
                if preset.availability(key_present)
                    == crate::render::tiles::preset::Availability::Available
                {
                    self.view.tiles.preset = preset;
                    tile_preset_status(&mut self.view);
                } else {
                    self.view.status =
                        format!("{} requires NCVIEW_MAPTILER_KEY", preset.display_name());
                }
                None
            }
            Command::ClearTileCache => {
                self.view.overlay = Some(Overlay::TileClear);
                None
            }
            Command::ConfirmClearTileCache => {
                self.view.overlay = None;
                crate::render::tiles::clear_cache();
                self.view.status = "map tile cache cleared".into();
                None
            }
            Command::ToggleColorScaleScope => {
                self.view.color_scale_scope = match self.view.color_scale_scope {
                    ColorScaleScope::CurrentView => ColorScaleScope::GlobalView,
                    ColorScaleScope::GlobalView => ColorScaleScope::CurrentView,
                };
                if !self.view.limits_manual {
                    // Changing the scope is an explicit request for a new
                    // automatic range. Once recomputed, time navigation keeps
                    // that range stable until another explicit limits action.
                    self.view.limits = None;
                }
                None
            }
            Command::ToggleScale => {
                self.view.scale_mode = match self.view.scale_mode {
                    ScaleMode::Linear => {
                        if self.view.is_diff {
                            self.view.limits =
                                self.view.slice.as_ref().and_then(absolute_slice_limits);
                            self.view.limits_manual = false;
                        } else if self
                            .view
                            .limits
                            .is_some_and(|(min, max)| min <= 0.0 || max <= 0.0)
                        {
                            self.view.limits =
                                self.view.slice.as_ref().and_then(positive_slice_limits);
                            self.view.limits_manual = false;
                        }
                        ScaleMode::Log
                    }
                    ScaleMode::Log => ScaleMode::Linear,
                };
                if self.view.scale_mode == ScaleMode::Log && self.view.limits.is_none() {
                    self.view.status = "log scale requires at least one positive value".into();
                }
                None
            }
            _ => unreachable!("command reducer received unrelated command"),
        }
    }

    pub fn select_variable(&mut self, variable: String) -> Option<Effect> {
        self.view.bounds_generation = Generation(self.view.bounds_generation.0.saturating_add(1));
        self.view.variable_search_active = false;
        self.variable_query.clear();
        self.view.variable_browser_index = 0;
        self.view.selected_variable = Some(variable.clone());
        if let Some(selected) = self.variables.iter().find(|item| item.name == variable) {
            self.view.axis_options = selected.dimensions.clone();
        }
        self.view.x_axis = None;
        self.view.y_axis = None;
        self.view.fixed_dimensions.clear();
        self.view.focused_fixed_dimension = 0;
        if self.view.axis_options.len() >= 2 {
            let (x, y) = default_axes(&self.view.axis_options);
            if !x.is_empty() && !y.is_empty() {
                self.view.x_axis = Some(x);
                self.view.y_axis = Some(y);
            }
        }
        self.view.selected_point = None;
        self.view.selected_points.clear();
        self.view.selected_coordinates = PointCoordinates::default();
        self.view.hover_point = None;
        self.view.zoom_bounds = None;
        self.view.zoom_approximation = None;
        self.view.full_bounds = None;
        self.view.limits = None;
        self.view.global_limits = None;
        self.view.limits_manual = false;
        self.view.drag = None;
        self.view.time_series.clear();
        self.view.time_series_labels.clear();
        self.view.plot_series.clear();
        self.view.sidebar_focused = false;
        self.view.depth_cursor = 0;
        self.view.level_labels.clear();
        let generation = self.next_generation();
        self.view.loading = LoadingState::Loading;
        let effect = Effect::ReadSlice {
            generation,
            variable,
        };
        self.pending.push_back(effect.clone());
        Some(effect)
    }

    fn apply_manual_limits(&mut self, min: f64, max: f64) {
        if min.is_finite() && max.is_finite() && min < max {
            self.view.limits = Some((min, max));
            self.view.limits_manual = true;
            self.view.overlay = None;
            self.view.limit_draft = None;
        } else {
            self.view.status = "limits require finite min < max".into();
        }
    }

    fn apply_filter(&mut self, min: f64, max: f64) {
        if min.is_finite() && max.is_finite() && min <= max {
            self.view.filter_range = Some((min, max));
            self.view.overlay = None;
            self.view.limit_draft = None;
        } else {
            self.view.status = "filter requires finite minimum ≤ maximum".into();
        }
    }
}

fn bounded_index(index: usize, delta: isize, length: usize) -> usize {
    if length == 0 {
        return 0;
    }
    index.saturating_add_signed(delta).min(length - 1)
}

fn plot_axis_options(dimensions: &[String], has_point: bool) -> Vec<PlotXAxis> {
    let mut axes = vec![PlotXAxis::ValidTime, PlotXAxis::SampleIndex];
    if !has_point {
        return axes;
    }
    if dimensions.is_empty() {
        axes.extend([PlotXAxis::Longitude, PlotXAxis::Latitude]);
        return axes;
    }
    for (index, dimension) in dimensions.iter().enumerate() {
        let lower = dimension.to_ascii_lowercase();
        let axis = if lower.contains("lon") || lower == "x" {
            PlotXAxis::Longitude
        } else if lower.contains("lat") || lower == "y" {
            PlotXAxis::Latitude
        } else if lower.contains("time") || lower == "date" {
            continue;
        } else {
            PlotXAxis::Dimension(index)
        };
        if !axes.contains(&axis) {
            axes.push(axis);
        }
    }
    axes
}

fn is_vertical_dimension(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("depth")
        || lower.contains("level")
        || lower.contains("lev")
        || lower.contains("pressure")
        || lower.contains("isobaric")
        || lower.contains("height")
        || lower.contains("hybrid")
}

fn default_axes(options: &[String]) -> (String, String) {
    let named = |tokens: &[&str]| {
        options
            .iter()
            .find(|name| {
                let lower = name.to_ascii_lowercase();
                tokens.iter().any(|token| lower.contains(token))
            })
            .cloned()
    };
    let x = named(&["longitude", "lon", "width", "column", "cols"]);
    let y = named(&["latitude", "lat", "height", "row", "rows"]);
    if let (Some(x), Some(y)) = (x, y) {
        return (x, y);
    }
    let eligible = options
        .iter()
        .filter(|name| {
            let lower = name.to_ascii_lowercase();
            !["time", "date", "depth", "level"]
                .iter()
                .any(|token| lower.contains(token))
        })
        .cloned()
        .collect::<Vec<_>>();
    let x = eligible
        .last()
        .cloned()
        .or_else(|| options.last().cloned())
        .unwrap_or_else(|| "lon".into());
    let y = eligible
        .iter()
        .rev()
        .nth(1)
        .cloned()
        .or_else(|| {
            options
                .iter()
                .find(|name| !name.eq_ignore_ascii_case(&x))
                .cloned()
        })
        .unwrap_or_else(|| "lat".into());
    (x, y)
}

pub fn positive_slice_limits(slice: &crate::data::slice::Slice2D) -> Option<(f64, f64)> {
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;
    for ((row, col), value) in slice.values.indexed_iter() {
        if slice.validity[(row, col)] == crate::data::slice::Validity::Finite && *value > 0.0 {
            min = min.min(*value);
            max = max.max(*value);
        }
    }
    min.is_finite().then_some((min, max))
}

pub fn absolute_slice_limits(slice: &crate::data::slice::Slice2D) -> Option<(f64, f64)> {
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;
    for ((row, col), value) in slice.values.indexed_iter() {
        let abs_val = value.abs();
        if slice.validity[(row, col)] == crate::data::slice::Validity::Finite && abs_val > 0.0 {
            min = min.min(abs_val);
            max = max.max(abs_val);
        }
    }
    min.is_finite().then_some((min, max))
}

fn axis_pair_is_reversed(
    x: &str,
    y: &str,
    current_x: Option<&str>,
    current_y: Option<&str>,
) -> bool {
    let x = x.to_ascii_lowercase();
    let y = y.to_ascii_lowercase();
    if let (Some(current_x), Some(current_y)) = (current_x, current_y) {
        return x == current_y.to_ascii_lowercase() && y == current_x.to_ascii_lowercase();
    }
    (x.contains("lat") && y.contains("lon")) || (x == "y" && y == "x")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaletteEntry {
    pub label: &'static str,
    pub shortcut: &'static str,
}

pub const COMMAND_PALETTE: &[PaletteEntry] = &[
    PaletteEntry {
        label: "Show help",
        shortcut: "?",
    },
    PaletteEntry {
        label: "Choose colormap",
        shortcut: "c",
    },
    PaletteEntry {
        label: "Reverse colormap",
        shortcut: "v",
    },
    PaletteEntry {
        label: "Cycle image interpolation",
        shortcut: "i",
    },
    PaletteEntry {
        label: "Export current slice with colorbar",
        shortcut: "e",
    },
    PaletteEntry {
        label: "Automatic color limits",
        shortcut: "a",
    },
    PaletteEntry {
        label: "Toggle current/global color scale",
        shortcut: "z",
    },
    PaletteEntry {
        label: "Edit color limits",
        shortcut: "l",
    },
    PaletteEntry {
        label: "Mask data outside range",
        shortcut: "f",
    },
    PaletteEntry {
        label: "Clear data mask",
        shortcut: "",
    },
    PaletteEntry {
        label: "Reset zoom",
        shortcut: "r",
    },
    PaletteEntry {
        label: "Set view bounds",
        shortcut: "",
    },
    PaletteEntry {
        label: "Toggle logical/projected grid",
        shortcut: "g",
    },
    PaletteEntry {
        label: "Toggle filled map backdrop",
        shortcut: "b",
    },
    PaletteEntry {
        label: "Toggle linear/log color scale",
        shortcut: "s",
    },
    PaletteEntry {
        label: "Increase playback speed",
        shortcut: "",
    },
    PaletteEntry {
        label: "Decrease playback speed",
        shortcut: "",
    },
    PaletteEntry {
        label: "Open axis selector",
        shortcut: "x",
    },
    PaletteEntry {
        label: "Previous variable",
        shortcut: "↑",
    },
    PaletteEntry {
        label: "Next variable",
        shortcut: "↓",
    },
    PaletteEntry {
        label: "Previous time slice",
        shortcut: "←",
    },
    PaletteEntry {
        label: "Next time slice",
        shortcut: "→",
    },
    PaletteEntry {
        label: "Previous depth slice",
        shortcut: "[",
    },
    PaletteEntry {
        label: "Next depth slice",
        shortcut: "]",
    },
    PaletteEntry {
        label: "Focus level list",
        shortcut: "Tab",
    },
    PaletteEntry {
        label: "Search variables",
        shortcut: "/",
    },
    PaletteEntry {
        label: "Previous file",
        shortcut: "{",
    },
    PaletteEntry {
        label: "Next file",
        shortcut: "}",
    },
    PaletteEntry {
        label: "Open formula editor",
        shortcut: "=",
    },
    PaletteEntry {
        label: "Toggle streamed map tiles",
        shortcut: "B",
    },
    PaletteEntry {
        label: "Cycle map tile style",
        shortcut: "Alt+b",
    },
    PaletteEntry {
        label: "Choose map tile style",
        shortcut: "",
    },
    PaletteEntry {
        label: "Clear map tile cache",
        shortcut: "",
    },
];

pub fn palette_matches(query: &str) -> Vec<usize> {
    let query = query.to_ascii_lowercase();
    COMMAND_PALETTE
        .iter()
        .enumerate()
        .filter(|(_, entry)| fuzzy_match(entry.label, &query))
        .map(|(index, _)| index)
        .collect()
}

pub fn palette_catalog_matches(catalog: &[Palette], query: &str) -> Vec<usize> {
    let query = query.to_ascii_lowercase();
    catalog
        .iter()
        .enumerate()
        .filter(|(_, palette)| {
            fuzzy_match(palette.name(), &query) || fuzzy_match(palette.category().name(), &query)
        })
        .map(|(index, _)| index)
        .collect()
}

fn tile_preset_status(view: &mut ViewModel) {
    let preset = view.tiles.preset;
    let mut status = format!("map tiles: {}", preset.display_name());
    if preset == crate::render::tiles::preset::PresetId::Positron
        && !view.tiles.positron_notice_shown
        && crate::render::tiles::credentials::key_for(preset).is_none()
    {
        view.tiles.positron_notice_shown = true;
        status.push_str(" — keyless tiles may be watermarked; set NCVIEW_CARTO_KEY");
    }
    view.status = status;
}

fn fuzzy_match(value: &str, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    let normalized = value.to_ascii_lowercase();
    let mut chars = normalized.chars();
    query
        .chars()
        .all(|needle| chars.by_ref().any(|candidate| candidate == needle))
}

fn palette_command(index: usize) -> Command {
    match index {
        0 => Command::ToggleHelp,
        1 => Command::OpenPalettePicker,
        2 => Command::TogglePaletteReverse,
        3 => Command::CycleImageFilter,
        4 => Command::ExportCurrent,
        5 => Command::AutomaticLimits,
        6 => Command::ToggleColorScaleScope,
        7 => Command::OpenLimits,
        8 => Command::OpenFilter,
        9 => Command::ClearFilter,
        10 => Command::ResetZoom,
        11 => Command::OpenViewBounds,
        12 => Command::ToggleGridMode,
        13 => Command::ToggleLandBorders,
        14 => Command::ToggleScale,
        15 => Command::IncreasePlaybackSpeed,
        16 => Command::DecreasePlaybackSpeed,
        17 => Command::OpenAxisOverlay,
        18 => Command::SelectVariable(0),
        19 => Command::SelectVariable(1),
        20 => Command::MoveTime(-1),
        21 => Command::MoveTime(1),
        22 => Command::MoveDepth(-1),
        23 => Command::MoveDepth(1),
        24 => Command::ToggleSidebarFocus,
        25 => Command::OpenVariableSearch,
        26 => Command::PreviousFile,
        27 => Command::NextFile,
        28 => Command::OpenFormulaEditor,
        29 => Command::ToggleMapTiles,
        30 => Command::CycleTilePreset,
        31 => Command::OpenTilePreset,
        32 => Command::ClearTileCache,
        _ => Command::ToggleHelp,
    }
}

#[cfg(test)]
mod raw_dimension_navigation_tests {
    use super::*;

    fn variable(name: &str, dimensions: &[&str]) -> Variable {
        Variable {
            name: name.into(),
            dimensions: dimensions.iter().map(|value| (*value).into()).collect(),
            numeric: true,
            units: None,
            long_name: None,
            standard_name: None,
        }
    }

    #[test]
    fn raw_tile_variable_defaults_to_width_by_height_and_switch_resets_indices() {
        let mut state = AppState {
            variables: vec![
                variable("brdf", &["SAT_Tile_Height", "SAT_Tile_Width", "Kernel_Num"]),
                variable("other", &["Row", "Column"]),
            ],
            ..AppState::default()
        };
        state.reduce(Command::SelectVariableAt(0));
        assert_eq!(state.view.x_axis.as_deref(), Some("SAT_Tile_Width"));
        assert_eq!(state.view.y_axis.as_deref(), Some("SAT_Tile_Height"));
        state.view.fixed_dimensions = vec![FixedDimension {
            name: "Kernel_Num".into(),
            index: 2,
            length: 3,
        }];
        state.reduce(Command::SelectVariableAt(1));
        assert!(state.view.fixed_dimensions.is_empty());
        assert_eq!(state.view.x_axis.as_deref(), Some("Column"));
        assert_eq!(state.view.y_axis.as_deref(), Some("Row"));
    }

    #[test]
    fn fixed_dimension_navigation_is_bounded_and_each_dimension_is_independent() {
        let mut state = AppState::default();
        state.view.fixed_dimensions = vec![
            FixedDimension {
                name: "Retrieval".into(),
                index: 0,
                length: 2,
            },
            FixedDimension {
                name: "Kernel_Num".into(),
                index: 0,
                length: 3,
            },
        ];
        state.reduce(Command::MoveFixedDimension(-1));
        assert_eq!(state.view.fixed_dimensions[0].index, 0);
        state.reduce(Command::MoveFixedDimension(1));
        state.reduce(Command::CycleFixedDimension(1));
        state.reduce(Command::MoveFixedDimension(2));
        assert_eq!(state.view.fixed_dimensions[0].index, 1);
        assert_eq!(state.view.fixed_dimensions[1].index, 2);
        state.reduce(Command::MoveFixedDimension(1));
        assert_eq!(state.view.fixed_dimensions[1].index, 2);
    }

    #[test]
    fn reset_variable_view_restores_defaults_and_keeps_selected_variable() {
        let mut state = AppState {
            variables: vec![variable("temperature", &["latitude", "longitude", "time"])],
            ..AppState::default()
        };
        state.reduce(Command::SelectVariableAt(0));
        state.view.time_length = 4;
        state.view.time_index = 3;
        state.view.depth_length = 5;
        state.view.depth_index = 2;
        state.view.depth_cursor = 4;
        state.view.palette = Palette::Magma.toggle_reversed();
        state.view.scale_mode = ScaleMode::Log;
        state.view.color_scale_scope = ColorScaleScope::GlobalView;
        state.view.limits = Some((2.0, 20.0));
        state.view.limits_manual = true;
        state.view.filter_range = Some((4.0, 10.0));
        state.view.zoom_bounds = Some(Bounds::new(1, 3, 2, 5).unwrap());
        state.view.grid_mode = GridMode::Projected;
        state.view.show_land_borders = true;
        state.view.playing = true;
        state.view.playback_speed = 4.0;
        state.view.selected_point = Some((1, 2));
        state.view.selected_points = vec![(1, 2)];

        state.reduce(Command::ResetVariableView);

        assert_eq!(state.view.selected_variable.as_deref(), Some("temperature"));
        assert_eq!(state.view.time_index, 0);
        assert_eq!(state.view.depth_index, 0);
        assert_eq!(state.view.depth_cursor, 0);
        assert_eq!(state.view.palette, Palette::Viridis);
        assert_eq!(state.view.scale_mode, ScaleMode::Linear);
        assert_eq!(state.view.color_scale_scope, ColorScaleScope::CurrentView);
        assert_eq!(state.view.limits, None);
        assert!(!state.view.limits_manual);
        assert_eq!(state.view.filter_range, None);
        assert_eq!(state.view.zoom_bounds, None);
        assert_eq!(state.view.grid_mode, GridMode::Logical);
        assert!(!state.view.show_land_borders);
        assert!(!state.view.playing);
        assert_eq!(state.view.playback_speed, 1.0);
        assert_eq!(state.view.selected_point, None);
        assert!(state.view.selected_points.is_empty());
        assert_eq!(state.view.x_axis.as_deref(), Some("longitude"));
        assert_eq!(state.view.y_axis.as_deref(), Some("latitude"));
    }

    #[test]
    fn selecting_non_plottable_variable_does_not_assign_ghost_axes() {
        let mut state = AppState {
            variables: vec![variable("profile", &["pressure"])],
            ..AppState::default()
        };
        state.reduce(Command::SelectVariableAt(0));
        assert_eq!(state.view.selected_variable.as_deref(), Some("profile"));
        assert!(state.view.x_axis.is_none());
        assert!(state.view.y_axis.is_none());
    }

    #[test]
    fn selecting_unsupported_variable_keeps_the_last_valid_slice_visible() {
        let mut state = AppState {
            variables: vec![variable("scalar", &[])],
            ..AppState::default()
        };
        let previous = crate::data::slice::Slice2D {
            values: ndarray::Array2::from_elem((1, 1), 42.0),
            validity: ndarray::Array2::from_elem((1, 1), crate::data::slice::Validity::Finite),
            source_bounds: Bounds::new(0, 1, 0, 1).unwrap(),
            statistics: None,
            coordinates: None,
            is_diff: false,
            flip_vertical: false,
        };
        state.set_slice(previous);
        state.reduce(Command::SelectVariableAt(0));
        assert_eq!(state.view.slice.as_ref().unwrap().values[(0, 0)], 42.0);
    }
}

#[cfg(test)]
mod view_bounds_draft_tests {
    use super::*;
    use crate::data::{bounds::NumericBounds, slice::Bounds};

    #[test]
    fn opening_bounds_draft_and_tab_focus_keeps_current_zoom() {
        let mut state = AppState::default();
        let current = Bounds::new(1, 4, 2, 7).unwrap();
        state.view.zoom_bounds = Some(current);

        state.reduce(Command::OpenViewBounds);
        assert_eq!(state.view.overlay, Some(Overlay::ViewBounds));
        let draft = state.view.view_bounds_draft.as_ref().unwrap();
        assert_eq!(
            draft.fields,
            [String::new(), String::new(), String::new(), String::new()]
        );
        assert_eq!(draft.active, 0);

        state.reduce(Command::InputChar('2'));
        state.reduce(Command::NextLimitField);
        assert_eq!(state.view.view_bounds_draft.as_ref().unwrap().active, 1);
        assert_eq!(
            state.view.view_bounds_draft.as_ref().unwrap().fields[0],
            "2"
        );
        assert_eq!(state.view.zoom_bounds, Some(current));
    }

    #[test]
    fn invalid_bounds_draft_preserves_the_current_zoom_and_reports_error() {
        let mut state = AppState::default();
        let current = Bounds::new(1, 4, 2, 7).unwrap();
        state.view.zoom_bounds = Some(current);
        state.reduce(Command::OpenViewBounds);
        state.view.view_bounds_draft.as_mut().unwrap().fields =
            ["20".into(), "10".into(), "0".into(), "1".into()];

        let effect = state.reduce(Command::ApplyViewBounds);
        assert!(effect.is_none());
        assert_eq!(state.view.zoom_bounds, Some(current));
        assert_eq!(state.view.overlay, Some(Overlay::ViewBounds));
        assert!(
            state
                .view
                .view_bounds_draft
                .as_ref()
                .unwrap()
                .error
                .is_some()
        );
    }

    #[test]
    fn valid_bounds_draft_emits_resolution_and_commits_only_on_acceptance() {
        let mut state = AppState {
            variables: vec![Variable {
                name: "temp".into(),
                dimensions: vec!["lat".into(), "lon".into()],
                numeric: true,
                units: None,
                long_name: None,
                standard_name: None,
            }],
            ..AppState::default()
        };
        state.view.selected_variable = Some("temp".into());
        state.view.x_axis = Some("lon".into());
        state.view.y_axis = Some("lat".into());
        let current = Bounds::new(1, 4, 2, 7).unwrap();
        state.view.zoom_bounds = Some(current);
        state.reduce(Command::OpenViewBounds);
        state.view.view_bounds_draft.as_mut().unwrap().fields =
            ["-90".into(), "+90".into(), "-30".into(), "30".into()];

        let effect = state.reduce(Command::ApplyViewBounds).unwrap();
        assert!(matches!(
            effect,
            Effect::ResolveViewBounds {
                bounds: NumericBounds {
                    min_x: -90.0,
                    max_x: 90.0,
                    min_y: -30.0,
                    max_y: 30.0,
                },
                ..
            }
        ));
        assert_eq!(state.view.zoom_bounds, Some(current));
    }

    #[test]
    fn cancel_bounds_draft_closes_it_without_changing_zoom() {
        let mut state = AppState {
            variables: vec![Variable {
                name: "field".into(),
                dimensions: vec!["y".into(), "x".into()],
                numeric: true,
                units: None,
                long_name: None,
                standard_name: None,
            }],
            ..AppState::default()
        };
        state.view.selected_variable = Some("field".into());
        state.view.x_axis = Some("x".into());
        state.view.y_axis = Some("y".into());
        let current = Bounds::new(1, 4, 2, 7).unwrap();
        state.view.zoom_bounds = Some(current);
        state.reduce(Command::OpenViewBounds);
        state.view.view_bounds_draft.as_mut().unwrap().fields =
            ["1".into(), "2".into(), "3".into(), "4".into()];
        let Some(Effect::ResolveViewBounds { generation, .. }) =
            state.reduce(Command::ApplyViewBounds)
        else {
            panic!("valid bounds draft should start resolution");
        };
        state.reduce(Command::CancelViewBounds);
        assert!(state.view.overlay.is_none());
        assert!(state.view.view_bounds_draft.is_none());
        assert_eq!(state.view.zoom_bounds, Some(current));
        assert!(!state.accept_view_bounds(generation, Ok(Bounds::new(0, 1, 0, 1).unwrap())));
        assert_eq!(state.view.zoom_bounds, Some(current));
    }

    #[test]
    fn resolution_error_preserves_zoom_and_success_commits_resolved_indices() {
        let mut state = AppState::default();
        let current = Bounds::new(1, 4, 2, 7).unwrap();
        let resolved = Bounds::new(3, 8, 5, 9).unwrap();
        state.view.zoom_bounds = Some(current);
        state.reduce(Command::OpenViewBounds);
        let generation = state.view.bounds_generation;

        assert!(state.accept_view_bounds(generation, Err("no coordinate samples overlap".into())));
        assert_eq!(state.view.zoom_bounds, Some(current));
        assert!(
            state
                .view
                .view_bounds_draft
                .as_ref()
                .unwrap()
                .error
                .is_some()
        );
        assert!(state.accept_view_bounds(generation, Ok(resolved)));
        assert_eq!(state.view.zoom_bounds, Some(resolved));
        assert!(state.view.overlay.is_none());
    }
}

#[cfg(test)]
mod palette_picker_state_tests {
    use super::*;

    fn picker_state() -> AppState {
        let mut state = AppState::default();
        state.view.palette = Palette::Plasma.toggle_reversed();
        state.view.palette_catalog = vec![Palette::Viridis, Palette::Plasma, Palette::Magma];
        state
    }

    #[test]
    fn picker_draft_is_separate_from_applied_palette_and_command_search_state() {
        let mut state = AppState::default();
        state.view.palette = Palette::Plasma.toggle_reversed();
        state.view.palette_query = "temperature".into();
        state.view.palette_index = 4;
        let applied = state.view.palette.clone();

        assert!(state.view.palette_picker.is_none());
        state.view.palette_picker = Some(PalettePickerState {
            focused_palette: applied.clone(),
            query: String::new(),
        });

        assert_eq!(state.view.palette, applied);
        assert_eq!(
            state
                .view
                .palette_picker
                .as_ref()
                .map(|picker| &picker.focused_palette),
            Some(&applied)
        );
        assert!(state.view.palette.is_reversed());
        assert_eq!(state.view.palette_query, "temperature");
        assert_eq!(state.view.palette_index, 4);
    }

    #[test]
    fn opening_picker_copies_applied_palette_and_focus_does_not_apply_it() {
        let mut state = picker_state();
        let applied = state.view.palette.clone();

        state.reduce(Command::OpenPalettePicker);
        assert_eq!(state.view.overlay, Some(Overlay::PalettePicker));
        assert_eq!(
            state.view.palette_picker.as_ref().unwrap().focused_palette,
            applied
        );

        state.reduce(Command::MovePalettePicker(1));
        assert_eq!(state.view.palette, applied);
        assert_eq!(
            state.view.palette_picker.as_ref().unwrap().focused_palette,
            Palette::Magma.toggle_reversed()
        );
    }

    #[test]
    fn palette_picker_query_filters_case_insensitively_and_clamps_focus() {
        let mut state = picker_state();
        state.view.palette = Palette::Viridis;
        state.reduce(Command::OpenPalettePicker);
        state.reduce(Command::InputChar('p'));
        state.reduce(Command::InputChar('L'));

        let picker = state.view.palette_picker.as_ref().unwrap();
        assert_eq!(picker.query, "pL");
        assert_eq!(picker.focused_palette, Palette::Plasma);
        state.reduce(Command::MovePalettePicker(1));
        assert_eq!(
            state.view.palette_picker.as_ref().unwrap().focused_palette,
            Palette::Plasma
        );
        state.reduce(Command::DeleteInput);
        assert_eq!(state.view.palette_picker.as_ref().unwrap().query, "p");
        state.reduce(Command::CancelPalettePicker);
        assert_eq!(state.view.palette, Palette::Viridis);
    }

    #[test]
    fn committing_picker_applies_focused_orientation_and_closes_picker() {
        let mut state = picker_state();
        state.reduce(Command::OpenPalettePicker);
        state.reduce(Command::MovePalettePicker(1));
        state.reduce(Command::CommitPalettePicker);

        assert_eq!(state.view.palette, Palette::Magma.toggle_reversed());
        assert_eq!(state.view.overlay, None);
        assert!(state.view.palette_picker.is_none());
    }

    #[test]
    fn picker_focus_is_bounded_and_survives_resize_with_applied_choice_retained() {
        let mut state = AppState::default();
        state.view.palette_catalog = vec![
            Palette::Viridis,
            Palette::Plasma,
            Palette::Turbo,
            Palette::Inferno,
            Palette::Magma,
            Palette::Cividis,
            Palette::Cool,
            Palette::Warm,
            Palette::CoolWarm,
            Palette::Cubehelix,
            Palette::Spectral,
        ];
        state.view.palette = Palette::Viridis;
        state.reduce(Command::OpenPalettePicker);
        state.reduce(Command::MovePalettePicker(8));
        let focused = Palette::CoolWarm;
        assert_eq!(
            state.view.palette_picker.as_ref().unwrap().focused_palette,
            focused
        );
        state.reduce(Command::MovePalettePicker(99));
        assert_eq!(
            state.view.palette_picker.as_ref().unwrap().focused_palette,
            Palette::Spectral
        );
        state.reduce(Command::Resize {
            width: 24,
            height: 8,
        });
        assert_eq!(state.view.palette, Palette::Viridis);
        assert_eq!(
            state.view.palette_picker.as_ref().unwrap().focused_palette,
            Palette::Spectral
        );
    }
}

#[cfg(test)]
mod tile_state_tests {
    use super::{AppState, Command, Overlay};

    #[test]
    fn first_toggle_requires_consent_before_enabling() {
        let mut state = AppState::default();
        state.reduce(Command::ToggleMapTiles);
        assert_eq!(state.view.overlay, Some(Overlay::TileConsent));
        assert!(!state.view.tiles.enabled);
        assert!(!state.view.tiles.consent);
    }

    #[test]
    fn consent_enter_enables_and_second_toggle_disables() {
        let mut state = AppState::default();
        state.reduce(Command::ToggleMapTiles);
        state.reduce(Command::ConfirmTileConsent);
        assert!(state.view.tiles.enabled);
        assert!(state.view.tiles.consent);
        assert_eq!(state.view.overlay, None);
        state.reduce(Command::ToggleMapTiles);
        assert!(!state.view.tiles.enabled);
        // Consent persists for the session; re-enable skips the popup.
        state.reduce(Command::ToggleMapTiles);
        assert!(state.view.tiles.enabled);
        assert_eq!(state.view.overlay, None);
    }

    #[test]
    fn escaping_consent_does_not_enable_tiles() {
        let mut state = AppState::default();
        state.reduce(Command::ToggleMapTiles);
        state.reduce(Command::Quit);
        assert_eq!(state.view.overlay, None);
        assert!(!state.view.tiles.enabled);
        assert!(!state.view.tiles.consent);
    }

    #[test]
    fn tile_overlay_keys_map_to_consent_commands() {
        use crate::app::InputMode;
        use crate::events::input::command_from_key_with_mode;
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
        let mode = InputMode::TextOverlay(Overlay::TileConsent);
        assert_eq!(
            command_from_key_with_mode(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE), mode),
            Some(Command::ConfirmTileConsent)
        );
        assert_eq!(
            command_from_key_with_mode(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), mode),
            Some(Command::Quit)
        );
        // Typing must not leak into drafts while the consent popup is open.
        assert_eq!(
            command_from_key_with_mode(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE), mode),
            None
        );
    }

    #[test]
    fn cycling_skips_presets_that_need_a_missing_key() {
        let mut state = AppState::default();
        let key_present = crate::render::tiles::credentials::key_for(
            crate::render::tiles::preset::PresetId::MapTilerBasic,
        )
        .is_some();
        let mut seen = Vec::new();
        for _ in 0..8 {
            state.reduce(Command::CycleTilePreset);
            seen.push(state.view.tiles.preset);
            if !key_present {
                assert!(
                    !state.view.tiles.preset.requires_key(),
                    "cycling must skip unavailable MapTiler presets"
                );
            }
        }
        // Cycling revisit the start and stays within the available set.
        assert!(seen.contains(&crate::render::tiles::preset::PresetId::Osm));
        assert!(seen.contains(&crate::render::tiles::preset::PresetId::Positron));
    }

    #[test]
    fn committing_an_unavailable_preset_keeps_current_and_explains() {
        let mut state = AppState::default();
        if crate::render::tiles::credentials::key_for(
            crate::render::tiles::preset::PresetId::MapTilerBasic,
        )
        .is_some()
        {
            return; // environment supplies a key; availability path covered elsewhere
        }
        state.view.tiles.preset_index = 2; // MapTilerBasic
        state.reduce(Command::CommitTilePreset);
        assert_eq!(
            state.view.tiles.preset,
            crate::render::tiles::preset::PresetId::Osm
        );
        assert!(state.view.status.contains("NCVIEW_MAPTILER_KEY"));
        assert_eq!(state.view.overlay, None);
    }

    #[test]
    fn positron_keyless_notice_appears_once() {
        let mut state = AppState::default();
        if crate::render::tiles::credentials::key_for(
            crate::render::tiles::preset::PresetId::Positron,
        )
        .is_some()
        {
            return;
        }
        state.view.tiles.preset_index = 1; // Positron
        state.reduce(Command::CommitTilePreset);
        assert!(state.view.status.contains("watermarked"));
        state.view.tiles.preset_index = 0;
        state.reduce(Command::CommitTilePreset);
        state.view.tiles.preset_index = 1;
        state.reduce(Command::CommitTilePreset);
        assert!(!state.view.status.contains("watermarked"));
    }

    #[test]
    fn shift_b_toggles_tiles_and_plain_b_stays_land_borders() {
        use crate::events::input::command_from_key;
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
        assert_eq!(
            command_from_key(KeyEvent::new(KeyCode::Char('B'), KeyModifiers::SHIFT)),
            Some(Command::ToggleMapTiles)
        );
        assert_eq!(
            command_from_key(KeyEvent::new(KeyCode::Char('b'), KeyModifiers::NONE)),
            Some(Command::ToggleLandBorders)
        );
        assert_eq!(
            command_from_key(KeyEvent::new(KeyCode::Char('b'), KeyModifiers::ALT)),
            Some(Command::CycleTilePreset)
        );
    }
}
