use dotodo_protocol::CivilDate;
use jiff::civil::{Date, Weekday};
use leptos::prelude::*;

pub fn weekday_sunday_zero(w: Weekday) -> usize {
    match w {
        Weekday::Sunday => 0,
        Weekday::Monday => 1,
        Weekday::Tuesday => 2,
        Weekday::Wednesday => 3,
        Weekday::Thursday => 4,
        Weekday::Friday => 5,
        Weekday::Saturday => 6,
    }
}

pub fn shift_month(year: i16, month: i8, delta: i8) -> (i16, i8) {
    let total = (year as i32) * 12 + (month as i32 - 1) + (delta as i32);
    let new_year = (total.div_euclid(12)) as i16;
    let new_month = (total.rem_euclid(12) + 1) as i8;
    (new_year, new_month)
}

/// Pure calendar grid cells for `(year, month)`: `None` for leading empty slots, `Some(CivilDate)` for days.
pub fn month_grid_cells(year: i16, month: i8) -> Vec<Option<CivilDate>> {
    let Ok(first) = Date::new(year, month, 1) else {
        return Vec::new();
    };
    let leading = weekday_sunday_zero(first.weekday());
    let days_in_month = first.days_in_month();
    let mut cells = Vec::with_capacity(leading + days_in_month as usize);
    cells.resize(leading, None);
    for day in 1..=days_in_month {
        if let Ok(d) = CivilDate::new(year, month, day) {
            cells.push(Some(d));
        }
    }
    cells
}

/// Inline iOS-style monthly calendar picker.
#[component]
pub fn InlineCalendar(
    #[prop(into)] selected: Signal<CivilDate>,
    #[prop(into)] today: Signal<CivilDate>,
    on_select: Callback<CivilDate>,
) -> impl IntoView {
    let initial = selected.get_untracked();
    let (cal_year, set_cal_year) = signal(initial.year());
    let (cal_month, set_cal_month) = signal(initial.month());

    Effect::new(move |_| {
        let d = selected.get();
        set_cal_year.set(d.year());
        set_cal_month.set(d.month());
    });

    view! {
        <div class="inline-calendar">
            <div class="cal-header">
                <span class="cal-month-label">
                    {move || format!("{}年{}月", cal_year.get(), cal_month.get())}
                </span>
                <div class="cal-nav">
                    <button
                        type="button"
                        class="cal-nav-btn"
                        aria-label="上个月"
                        on:click=move |_| {
                            let (y, m) = shift_month(cal_year.get(), cal_month.get(), -1);
                            set_cal_year.set(y);
                            set_cal_month.set(m);
                        }
                    >
                        "‹"
                    </button>
                    <button
                        type="button"
                        class="cal-nav-btn"
                        aria-label="下个月"
                        on:click=move |_| {
                            let (y, m) = shift_month(cal_year.get(), cal_month.get(), 1);
                            set_cal_year.set(y);
                            set_cal_month.set(m);
                        }
                    >
                        "›"
                    </button>
                </div>
            </div>

            <div class="cal-weekdays">
                <span>"周日"</span>
                <span>"周一"</span>
                <span>"周二"</span>
                <span>"周三"</span>
                <span>"周四"</span>
                <span>"周五"</span>
                <span>"周六"</span>
            </div>

            <div class="cal-grid">
                {move || {
                    let sel = selected.get();
                    let t = today.get();
                    month_grid_cells(cal_year.get(), cal_month.get())
                        .into_iter()
                        .map(|cell| match cell {
                            None => view! { <span class="cal-cell-empty"></span> }.into_any(),
                            Some(d) => {
                                let cls = if d == sel {
                                    "cal-day is-selected"
                                } else if d == t {
                                    "cal-day is-today"
                                } else {
                                    "cal-day"
                                };
                                view! {
                                    <button
                                        type="button"
                                        class=cls
                                        on:click=move |_| on_select.run(d)
                                    >
                                        {d.day().to_string()}
                                    </button>
                                }
                                .into_any()
                            }
                        })
                        .collect_view()
                }}
            </div>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shifts_months_across_year_boundaries() {
        assert_eq!(shift_month(2026, 1, -1), (2025, 12));
        assert_eq!(shift_month(2026, 12, 1), (2027, 1));
        assert_eq!(shift_month(2026, 6, 1), (2026, 7));
        assert_eq!(shift_month(2026, 6, -6), (2025, 12));
    }

    #[test]
    fn builds_accurate_month_grid_cells() {
        // 2026-12-01 is Tuesday -> 2 leading empty slots (Sun, Mon), 31 days
        let cells = month_grid_cells(2026, 12);
        assert_eq!(cells.len(), 2 + 31);
        assert!(cells[0].is_none());
        assert!(cells[1].is_none());
        assert_eq!(cells[2], Some(CivilDate::new(2026, 12, 1).unwrap()));
        assert_eq!(cells[32], Some(CivilDate::new(2026, 12, 31).unwrap()));

        // Leap year Feb 2024 has 29 days
        let feb_leap = month_grid_cells(2024, 2);
        assert_eq!(
            feb_leap.iter().filter(|c| c.is_some()).count(),
            29
        );
    }
}
