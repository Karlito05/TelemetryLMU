use crate::{
    components::{
        button::button,
        color_picker::color_picker,
        dropdown::{DropdownItem, dropdown},
        number_input::number_input,
        switch::switch,
    },
    pages::telemetry::{edit_mode::graphs::graphs_main::GraphChange, telemetry_main::GraphInfo},
    providers::telemetry_provider::telemetry_value_type::TelemetryValueType,
};
use eframe::egui::*;

pub(in crate::pages::telemetry::edit_mode::graphs) fn graph_edit(
    ui: &mut Ui,
    index: usize,
    graph: &GraphInfo,
    size: Vec2,
    resizable: bool,
    corner_radius: CornerRadius,
) -> Option<GraphChange> {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());

    if resizable {
        let handle = Rect::from_min_max(
            pos2(rect.left(), rect.bottom() - 4.0),
            pos2(rect.right(), rect.bottom() + 4.0),
        );

        let response = ui.interact(handle, ui.id().with(index), Sense::drag());

        if response.dragged() {
            let new_height = graph.size_percent * (size.y + response.drag_delta().y) / size.y;

            return Some(GraphChange::Height(index, new_height - graph.size_percent));
        }

        if response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeVertical);
        }
    }

    ui.painter()
        .rect_filled(rect, corner_radius, Color32::from_rgb(22, 23, 28));

    let mut change = None;

    ui.place(rect, |ui: &mut Ui| {
        if rect.size().y > 200.0 {
            // Tall graphs: one field per row.
            ui.vertical_centered_justified(|ui: &mut Ui| {
                Grid::new(index)
                    .num_columns(2)
                    .spacing([8.0, 8.0])
                    .show(ui, |ui| {
                        draw_fields(ui, index, graph, &mut change, true, |ui| ui.end_row());
                    });
            })
            .response
        } else {
            // Short graphs: all fields on one line.
            ui.horizontal_centered(|ui: &mut Ui| {
                draw_fields(ui, index, graph, &mut change, false, |ui| {
                    ui.separator();
                });
            })
            .response
        }
    });

    change
}

/// Draws the editable properties of `graph`, calling `end_field` after each one (and after the
/// last one only if `end_last` is set). The last change the user made this frame is written to
/// `change`.
fn draw_fields(
    ui: &mut Ui,
    index: usize,
    graph: &GraphInfo,
    change: &mut Option<GraphChange>,
    end_last: bool,
    end_field: impl Fn(&mut Ui),
) {
    let field_label = |ui: &mut Ui, text: &str| {
        ui.add(Label::new(RichText::new(text).size(16.0).color(Color32::WHITE)).selectable(false));
    };

    field_label(ui, "Graph Type:");
    let mut new_type = graph.ref_val_type;
    dropdown(
        ui,
        vec2(140.0, 32.0),
        CornerRadius::same(8),
        Color32::from_white_alpha(25),
        &mut new_type,
        "Select a type",
        FontId::new(14.0, FontFamily::Proportional),
        TelemetryValueType::ALL
            .iter()
            .map(|value_type| DropdownItem {
                value: *value_type,
                display_value: value_type.to_string(),
            })
            .collect(),
    );
    if new_type != graph.ref_val_type {
        *change = Some(GraphChange::Type(index, new_type));
    }
    end_field(ui);

    field_label(ui, "Gridlines:");
    let new = number_input(
        ui,
        vec2(140.0, 32.0),
        CornerRadius::same(8),
        3,
        10,
        1,
        graph.n_gridlines,
        Color32::from_white_alpha(25),
        FontId::new(14.0, FontFamily::Proportional),
        Color32::WHITE,
    );
    if new != graph.n_gridlines {
        *change = Some(GraphChange::Gridlines(index, new));
    }
    end_field(ui);

    field_label(ui, "Show Reference:");
    let new = switch(
        ui,
        vec2(48.0, 24.0),
        CornerRadius::same(8),
        Color32::from_white_alpha(25),
        Color32::from_rgb(19, 141, 241),
        graph.show_ref,
    );
    if new != graph.show_ref {
        *change = Some(GraphChange::Reference(index, new));
    }
    end_field(ui);

    field_label(ui, "Color:");
    let new = color_picker(
        ui,
        vec2(110.0, 32.0),
        CornerRadius::same(8),
        graph.color,
        Color32::from_white_alpha(25),
        FontId::new(14.0, FontFamily::Proportional),
        Color32::WHITE,
    );
    if new != graph.color {
        *change = Some(GraphChange::Color(index, new));
    }
    end_field(ui);

    if button(
        ui,
        vec2(96.0, 32.0),
        CornerRadius::same(8),
        Color32::RED,
        "Delete",
        FontId::new(12.0, FontFamily::Proportional),
        Color32::WHITE,
    )
    .clicked()
    {
        *change = Some(GraphChange::Delete(index));
    }
    if end_last {
        end_field(ui);
    }
}
