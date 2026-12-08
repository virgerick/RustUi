//! Cuadrículas: [`Grid`] + [`GridRow`] (tabla estática, como `Grid` de SwiftUI) y
//! [`GridItem`], que define las columnas de [`crate::LazyVGrid`].

use rustui_render::kurbo::{Rect, Size};

use crate::style::Alignment;
use crate::view::{View, ViewSeq};
use crate::widget::{BuildCx, LayoutCx, NodeId, Proposal, Widget, align_in};

// ---------------------------------------------------------------------------------------
// Columnas de LazyVGrid

#[derive(Clone, Copy, Debug, PartialEq)]
enum GridSize {
    Fixed(f64),
    Flexible { min: f64, max: f64 },
    Adaptive { min: f64, max: f64 },
}

/// Definición de una columna de [`crate::LazyVGrid`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridItem(GridSize);

impl GridItem {
    /// Columna de ancho fijo.
    pub fn fixed(width: f64) -> Self {
        Self(GridSize::Fixed(width.max(0.0)))
    }

    /// Columna que se reparte el espacio sobrante con las demás flexibles.
    pub fn flexible() -> Self {
        Self(GridSize::Flexible {
            min: 10.0,
            max: f64::INFINITY,
        })
    }

    /// Tantas columnas como quepan, de al menos `min` de ancho cada una.
    pub fn adaptive(min: f64) -> Self {
        Self(GridSize::Adaptive {
            min: min.max(1.0),
            max: f64::INFINITY,
        })
    }

    /// Ancho mínimo (columnas flexibles o adaptativas).
    pub fn min(self, v: f64) -> Self {
        Self(match self.0 {
            GridSize::Flexible { max, .. } => GridSize::Flexible { min: v, max },
            GridSize::Adaptive { max, .. } => GridSize::Adaptive {
                min: v.max(1.0),
                max,
            },
            f => f,
        })
    }

    /// Ancho máximo (columnas flexibles o adaptativas).
    pub fn max(self, v: f64) -> Self {
        Self(match self.0 {
            GridSize::Flexible { min, .. } => GridSize::Flexible { min, max: v },
            GridSize::Adaptive { min, .. } => GridSize::Adaptive { min, max: v },
            f => f,
        })
    }
}

/// Ancho de cada columna real para un ancho disponible. Las adaptativas se expanden en
/// tantas columnas como quepan.
pub fn column_widths(items: &[GridItem], width: f64, spacing: f64) -> Vec<f64> {
    let width = if width.is_finite() {
        width.max(0.0)
    } else {
        0.0
    };
    // 1. Expandir las adaptativas en columnas flexibles.
    let fixed: f64 = items
        .iter()
        .map(|i| match i.0 {
            GridSize::Fixed(w) => w,
            GridSize::Flexible { min, .. } => min,
            GridSize::Adaptive { .. } => 0.0,
        })
        .sum();
    let others = items
        .iter()
        .filter(|i| !matches!(i.0, GridSize::Adaptive { .. }))
        .count();
    let adaptive = items.len() - others;
    let mut cols: Vec<(f64, f64, bool)> = Vec::new(); // (min, max, flexible)
    for item in items {
        match item.0 {
            GridSize::Fixed(w) => cols.push((w, w, false)),
            GridSize::Flexible { min, max } => cols.push((min, max.max(min), true)),
            GridSize::Adaptive { min, max } => {
                // Espacio para esta adaptativa (repartido si hay varias).
                let avail = (width - fixed - spacing * others as f64) / adaptive as f64;
                let k = (((avail + spacing) / (min + spacing)).floor() as usize).max(1);
                for _ in 0..k {
                    cols.push((min, max.max(min), true));
                }
            }
        }
    }
    // 2. Repartir el espacio libre entre las flexibles, respetando min/max.
    let n = cols.len();
    let mut widths: Vec<Option<f64>> = cols
        .iter()
        .map(|&(w, _, flex)| (!flex).then_some(w))
        .collect();
    loop {
        let used: f64 = widths.iter().flatten().sum();
        let free = width - spacing * n.saturating_sub(1) as f64 - used;
        let open: Vec<usize> = (0..n).filter(|&i| widths[i].is_none()).collect();
        if open.is_empty() {
            break;
        }
        let share = free / open.len() as f64;
        let mut clamped = false;
        for &i in &open {
            let (min, max, _) = cols[i];
            if share < min {
                widths[i] = Some(min);
                clamped = true;
            } else if share > max {
                widths[i] = Some(max);
                clamped = true;
            }
        }
        if !clamped {
            for i in open {
                widths[i] = Some(share);
            }
            break;
        }
    }
    widths.into_iter().map(|w| w.unwrap_or(0.0)).collect()
}

// ---------------------------------------------------------------------------------------
// Grid estático

/// Fila de un [`Grid`]: cada vista es una celda.
pub struct GridRow<C>(C);

impl<C: ViewSeq> GridRow<C> {
    pub fn new(cells: C) -> Self {
        Self(cells)
    }
}

impl<C: ViewSeq> View for GridRow<C> {
    fn build(self, cx: &mut BuildCx) -> NodeId {
        let mut children = Vec::new();
        self.0.build_seq(cx, &mut children);
        cx.add(GridRowWidget, children)
    }
}

/// Lo dimensiona y coloca el `Grid` que lo contiene.
pub(crate) struct GridRowWidget;

impl Widget for GridRowWidget {
    fn measure(&mut self, _cx: &mut LayoutCx, proposal: Proposal) -> Size {
        // Fuera de un Grid no tiene sentido; ocupa lo que le ofrezcan.
        proposal.replacing_unspecified(0.0)
    }

    fn debug_name(&self) -> &'static str {
        "GridRow"
    }
}

/// Tabla: las columnas toman el ancho de su celda más ancha y las filas el alto de su
/// celda más alta. Los hijos que no son [`GridRow`] (p. ej. `Divider`) ocupan todo el
/// ancho.
///
/// ```ignore
/// Grid::new((
///     GridRow::new((Text::new("Nombre"), TextField::new("", nombre))),
///     GridRow::new((Text::new("Correo"), TextField::new("", correo))),
/// ))
/// .alignment(Alignment::LEADING)
/// ```
pub struct Grid<C> {
    content: C,
    alignment: Alignment,
    h_spacing: f64,
    v_spacing: f64,
}

impl<C: ViewSeq> Grid<C> {
    pub fn new(content: C) -> Self {
        Self {
            content,
            alignment: Alignment::CENTER,
            h_spacing: 8.0,
            v_spacing: 8.0,
        }
    }

    /// Alineación de cada celda dentro de su espacio.
    pub fn alignment(mut self, alignment: Alignment) -> Self {
        self.alignment = alignment;
        self
    }

    pub fn horizontal_spacing(mut self, spacing: f64) -> Self {
        self.h_spacing = spacing;
        self
    }

    pub fn vertical_spacing(mut self, spacing: f64) -> Self {
        self.v_spacing = spacing;
        self
    }
}

impl<C: ViewSeq> View for Grid<C> {
    fn build(self, cx: &mut BuildCx) -> NodeId {
        let mut children = Vec::new();
        self.content.build_seq(cx, &mut children);
        cx.add(
            GridWidget {
                alignment: self.alignment,
                h_spacing: self.h_spacing,
                v_spacing: self.v_spacing,
                cols: Vec::new(),
                heights: Vec::new(),
            },
            children,
        )
    }
}

struct GridWidget {
    alignment: Alignment,
    h_spacing: f64,
    v_spacing: f64,
    cols: Vec<f64>,
    heights: Vec<f64>,
}

impl GridWidget {
    fn total_width(&self) -> f64 {
        self.cols.iter().sum::<f64>() + self.h_spacing * self.cols.len().saturating_sub(1) as f64
    }
}

impl Widget for GridWidget {
    fn measure(&mut self, cx: &mut LayoutCx, proposal: Proposal) -> Size {
        let n = cx.child_count();
        let is_row: Vec<bool> = (0..n).map(|i| cx.child_is::<GridRowWidget>(i)).collect();

        // 1. Ancho ideal y máximo de cada columna.
        let mut ideal: Vec<f64> = Vec::new();
        let mut max: Vec<f64> = Vec::new();
        for i in (0..n).filter(|&i| is_row[i]) {
            cx.with_child_cx(i, |row| {
                for j in 0..row.child_count() {
                    let w = row.measure_child(j, Proposal::default()).width;
                    let m = row
                        .measure_child(j, Proposal::new(Some(f64::INFINITY), None))
                        .width;
                    if ideal.len() <= j {
                        ideal.push(0.0);
                        max.push(0.0);
                    }
                    ideal[j] = ideal[j].max(w);
                    max[j] = max[j].max(m.max(w));
                }
            });
        }
        let mut cols = ideal;
        let spacing = self.h_spacing * cols.len().saturating_sub(1) as f64;
        if let Some(avail) = proposal.width.filter(|w| w.is_finite()) {
            let total: f64 = cols.iter().sum::<f64>() + spacing;
            if total > avail && total > spacing {
                // No cabe: se encogen proporcionalmente (el texto se ajusta en líneas).
                let k = ((avail - spacing).max(0.0)) / (total - spacing);
                cols.iter_mut().for_each(|c| *c *= k);
            } else {
                // Sobra: lo reciben las columnas flexibles (Spacer, formas, campos…).
                let mut free = avail - total;
                let mut flexible: Vec<usize> =
                    (0..cols.len()).filter(|&j| max[j] > cols[j]).collect();
                while free > 0.5 && !flexible.is_empty() {
                    let share = free / flexible.len() as f64;
                    flexible.retain(|&j| {
                        let add = share.min(max[j] - cols[j]);
                        cols[j] += add;
                        free -= add;
                        max[j] > cols[j] + 0.5
                    });
                }
            }
        }
        self.cols = cols;
        let width = self.total_width();

        // 2. Alto de cada fila.
        self.heights = (0..n)
            .map(|i| {
                if is_row[i] {
                    let cols = &self.cols;
                    cx.with_child_cx(i, |row| {
                        (0..row.child_count().min(cols.len()))
                            .map(|j| {
                                row.measure_child(j, Proposal::new(Some(cols[j]), None))
                                    .height
                            })
                            .fold(0.0, f64::max)
                    })
                } else {
                    cx.measure_child(i, Proposal::new(Some(width), None)).height
                }
            })
            .collect();
        let height = self.heights.iter().sum::<f64>()
            + self.v_spacing * self.heights.len().saturating_sub(1) as f64;
        Size::new(width, height)
    }

    fn place(&mut self, cx: &mut LayoutCx, rect: Rect) {
        let width = self.total_width();
        let (ax, ay) = (
            self.alignment.horizontal.factor(),
            self.alignment.vertical.factor(),
        );
        let mut y = rect.y0;
        for i in 0..cx.child_count().min(self.heights.len()) {
            let h = self.heights[i];
            let row_rect = Rect::new(rect.x0, y, rect.x0 + width, y + h);
            if cx.child_is::<GridRowWidget>(i) {
                cx.set_child_rect(i, row_rect);
                let cols = &self.cols;
                cx.with_child_cx(i, |row| {
                    let mut x = rect.x0;
                    let n = row.child_count();
                    for (j, &w) in cols.iter().enumerate().take(n) {
                        let cell = Rect::new(x, y, x + w, y + h);
                        let s = row.measure_child(j, Proposal::new(Some(w), Some(h)));
                        let s = Size::new(s.width.min(w), s.height.min(h));
                        row.place_child(j, align_in(cell, s, ax, ay));
                        x += w + self.h_spacing;
                    }
                });
            } else {
                let s = cx.measure_child(i, Proposal::new(Some(width), None));
                cx.place_child(
                    i,
                    align_in(row_rect, Size::new(s.width.min(width), h), ax, ay),
                );
            }
            y += h + self.v_spacing;
        }
    }

    fn debug_name(&self) -> &'static str {
        "Grid"
    }
}
