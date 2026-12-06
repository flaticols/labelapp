use labelapp_core::{BatchSpec, LabelDesign, MAX_BATCH_LABELS};

pub const MAX_LABELS: usize = 32;

/// Session-only set, in print order. Tape and print options are shared by all
/// labels; the active label supplies those settings to the existing inspector.
pub struct LabelSet {
    labels: Vec<LabelDesign>,
    active: usize,
}

impl LabelSet {
    pub fn new(design: LabelDesign) -> Self {
        Self {
            labels: vec![design],
            active: 0,
        }
    }

    pub fn labels(&self) -> &[LabelDesign] {
        &self.labels
    }

    pub fn active_index(&self) -> usize {
        self.active
    }

    pub fn active(&self) -> &LabelDesign {
        &self.labels[self.active]
    }

    pub fn active_mut(&mut self) -> &mut LabelDesign {
        &mut self.labels[self.active]
    }

    pub fn select(&mut self, index: usize) -> bool {
        if index >= self.labels.len() || index == self.active {
            return false;
        }
        self.active = index;
        true
    }

    pub fn add(&mut self, saved_name_exists: impl Fn(&str) -> bool) -> bool {
        if self.labels.len() >= MAX_LABELS {
            return false;
        }
        let name = self.available_name("Label", 1, saved_name_exists);
        self.labels.push(LabelDesign {
            name,
            tape: self.active().tape,
            print: self.active().print,
            ..LabelDesign::default()
        });
        self.active = self.labels.len() - 1;
        true
    }

    pub fn duplicate(&mut self, saved_name_exists: impl Fn(&str) -> bool) -> bool {
        if self.labels.len() >= MAX_LABELS {
            return false;
        }
        let mut copy = self.active().clone();
        let base = copy
            .name
            .rsplit_once(" Copy")
            .filter(|(_, suffix)| suffix.is_empty() || suffix.trim_start().parse::<usize>().is_ok())
            .map_or(copy.name.as_str(), |(base, _)| base);
        copy.name = self.available_name(&format!("{base} Copy"), 0, saved_name_exists);
        self.active += 1;
        self.labels.insert(self.active, copy);
        true
    }

    fn available_name(
        &self,
        prefix: &str,
        start: usize,
        saved_name_exists: impl Fn(&str) -> bool,
    ) -> String {
        let mut number = start;
        loop {
            let name = if number == 0 {
                prefix.to_owned()
            } else {
                format!("{prefix} {number}")
            };
            if !saved_name_exists(&name) && !self.labels.iter().any(|label| label.name == name) {
                return name;
            }
            number = if number == 0 { 2 } else { number + 1 };
        }
    }

    pub fn remove(&mut self) -> bool {
        if self.labels.len() == 1 {
            return false;
        }
        self.labels.remove(self.active);
        self.active = self.active.min(self.labels.len() - 1);
        true
    }

    pub fn move_active(&mut self, delta: isize) -> bool {
        let Some(target) = self.active.checked_add_signed(delta) else {
            return false;
        };
        if target >= self.labels.len() || target == self.active {
            return false;
        }
        self.labels.swap(self.active, target);
        self.active = target;
        true
    }

    pub fn sync_print_setup(&mut self) {
        let tape = self.active().tape;
        let print = self.active().print;
        for label in &mut self.labels {
            label.tape = tape;
            label.print = print;
        }
    }

    pub fn print_count(&self, variants_per_label: usize) -> Result<usize, String> {
        let count =
            self.labels.len() * variants_per_label * usize::from(self.active().print.copies.max(1));
        if self.labels.len() > 1 && count > MAX_BATCH_LABELS {
            return Err(format!(
                "This set would print {count} labels. The limit is {MAX_BATCH_LABELS} per set."
            ));
        }
        Ok(count)
    }

    pub fn expand_for_print(
        &self,
        batch: &BatchSpec,
        active_batch: &[LabelDesign],
    ) -> Result<Vec<LabelDesign>, String> {
        if self.labels.len() == 1 {
            return Ok(active_batch.to_vec());
        }
        // All labels expand to the same number of variants under a shared spec.
        // Keep a multi-label run within the existing batch safety limit.
        self.print_count(active_batch.len())?;
        let mut expanded = Vec::new();
        for (index, label) in self.labels.iter().enumerate() {
            expanded.extend(
                batch
                    .expand(label)
                    .map_err(|err| format!("Label {}: {err}", index + 1))?,
            );
        }
        Ok(expanded)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use labelapp_core::BlockKind;

    #[test]
    fn copies_are_independent_and_reorder_with_selection() {
        let original = LabelDesign::default();
        let mut set = LabelSet::new(original.clone());
        assert!(set.duplicate(|_| false));
        set.active_mut().blocks[0].kind = BlockKind::default_qr();
        assert!(set.move_active(-1));
        assert_eq!(set.active_index(), 0);
        assert_eq!(set.labels()[1], original);
        assert!(set.remove());
        assert_eq!(set.active(), &original);
        assert!(!set.remove());
    }

    #[test]
    fn expansion_keeps_label_order_and_bounds_total_copies() {
        let mut set = LabelSet::new(LabelDesign::default());
        set.add(|_| false);
        set.move_active(-1);
        let batch = BatchSpec::sequence_default();
        let preview = batch.expand(set.active()).unwrap();
        let expanded = set.expand_for_print(&batch, &preview).unwrap();
        assert_eq!(expanded.len(), 10);
        assert_eq!(expanded[0].name, set.active().name);
        assert_eq!(expanded[5].name, set.labels()[1].name);
        set.active_mut().print.copies = 21;
        set.sync_print_setup();
        assert_eq!(set.labels()[1].print.copies, 21);
        assert!(set.expand_for_print(&batch, &preview).is_err());
    }

    #[test]
    fn duplicate_names_avoid_open_labels_and_saved_templates() {
        let mut set = LabelSet::new(LabelDesign {
            name: "Port".into(),
            ..LabelDesign::default()
        });
        assert!(set.duplicate(|name| name == "Port Copy"));
        assert_eq!(set.active().name, "Port Copy 2");
        assert!(set.duplicate(|name| name == "Port Copy"));
        assert_eq!(set.active().name, "Port Copy 3");
    }
}
