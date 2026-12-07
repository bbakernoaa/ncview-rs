use ratatui::{
    Frame,
    layout::Rect,
    style::Style,
    widgets::{Block, Clear, Paragraph},
};

use super::theme;

/// The full help popup text, shared by the popup renderer and the palette/help
/// drift-guard test. Every command-palette shortcut must appear verbatim here.
pub fn help_text() -> String {
    "Keyboard\n\
  q / Esc       quit (Esc closes a dialog first)\n\
  ↑ / ↓         previous / next variable\n\
  ← / →         previous / next time slice\n\
  < / >         previous / next time slice\n\
  Space         play / pause timeline\n\
  - / +         decrease / increase playback speed\n\
  { / }         previous / next file\n\
  [ / ]         previous / next depth slice\n\
  , / .         select previous / next extra dimension\n\
  ; / '         previous / next index in selected dimension\n\
  Tab           focus the sidebar level list (Tab/Esc leaves it)\n\
  Shift+arrows   pan the zoomed map\n\
  c             choose colormap with preview\n\
  v             reverse colormap\n\
  F             flip display vertically\n\
  i             cycle interpolation (set NCVIEW_SCIENTIFIC_RENDERING=0 to unlock)\n\
  e             export current slice (PNG + SVG + JSON)\n\
  =             formula editor: derive variables, e.g. O3[1]-O3[2], mean(T)\n\
  a             automatic limits\n\
  l             edit min/max limits\n\
  f             mask data outside a range\n\
  s             toggle linear/log color scale\n\
  z             toggle current/global color scale\n\
  r             reset zoom to the full view\n\
  R             reset variable settings and view\n\
  Ctrl-P / :    command palette → Set view bounds\n\
  drag map      zoom to a rectangle; drag zoomed map to pan\n\
  Shift+drag    zoom again while already zoomed\n\
  g             logical/projected grid\n\
  b             toggle filled land/ocean map backdrop\n\
  B             toggle streamed map tile backdrop (opt-in network)\n\
  Alt+b         cycle map tile style (OSM/Positron/MapTiler)\n\
  Enter         open pinned point plot menu\n\
  p             open point plot chooser\n\
  t / d / h     choose time series / scatter / histogram in plot chooser\n\
  k / u         choose CDF / vertical profile in plot chooser\n\
  m             add/remove the hovered point from the plot selection\n\
  Tab           switch plot axis; arrows change the selected axis\n\
Mouse\n\
  move over map  hover row/col/value readout\n\
  click map      pin point (◆), then Enter or p for plot choices\n\
  hover + m      accumulate multiple points for multi-trace plots\n\
  click a sidebar button, variable, timeline play/pause, or speed control\n\
  click / drag the level bar  seek the vertical level\n\
  wheel over the sidebar  scroll the level or variable list\n\
  right-click or ? closes this help\n\
Command palette\n\
  Ctrl-P / :    search actions, then Enter to run\n\
  /             browse and search all plottable variables\n\
Colormap chooser\n\
  ↑ / ↓         browse colormaps; preview follows focus\n\
  Enter         apply focused colormap; Esc cancels\n\
  v             reverse focused preview in chooser\n\
Limits dialog: type numbers, Tab switches fields, Enter applies, Esc cancels"
        .to_string()
}

pub fn render(frame: &mut Frame, area: Rect) {
    let width = area.width.saturating_mul(3) / 4;
    let height = area.height.saturating_mul(3) / 5;
    let popup = Rect {
        x: area.x + area.width.saturating_sub(width) / 2,
        y: area.y + area.height.saturating_sub(height) / 2,
        width,
        height,
    };
    let shadow = Rect {
        x: popup.x.saturating_add(1),
        y: popup.y.saturating_add(1),
        width: popup.width,
        height: popup.height,
    };
    frame.render_widget(Clear, popup);
    frame.render_widget(
        Block::default().style(Style::default().bg(theme::SHADOW)),
        shadow,
    );
    frame.render_widget(
        Paragraph::new(help_text())
            .block(theme::panel("󰋖  Help", theme::TEAL).title_top(theme::close_button())),
        popup,
    );
}

#[cfg(test)]
mod tests {
    #[test]
    fn help_describes_palette_picker_controls() {
        let text = super::help_text();
        assert!(text.contains("c             choose colormap with preview"));
        assert!(text.contains("↑ / ↓         browse colormaps"));
        assert!(text.contains("Enter         apply focused colormap; Esc cancels"));
        assert!(text.contains("v             reverse focused preview in chooser"));
    }
}
