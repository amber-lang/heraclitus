use std::collections::HashMap;

use super::reader::Reader;
use crate::compiling_rules::Region;

#[derive(PartialEq, Eq)]
pub enum RegionReaction {
    Begin(bool),
    End(bool),
    Pass,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CompiledRegion {
    pub name: String,
    pub begin: String,
    pub end: String,
    end_last_byte: Option<u8>,
    interp: Vec<usize>,
    interp_first_bytes: [bool; 256],
    has_empty_begin_interp: bool,
    missing_reference: Option<String>,
    pub tokenize: bool,
    pub allow_unclosed_region: bool,
    pub global: bool,
    pub singleline: bool,
    pub ignore_escaped: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CompiledRegionTable {
    regions: Vec<CompiledRegion>,
}

impl CompiledRegionTable {
    pub fn new(root: &Region) -> Self {
        let mut regions = Vec::new();
        let mut raw_interps = Vec::new();
        let mut pending_refs = Vec::new();
        let mut id_to_index = HashMap::new();

        fn flatten(
            region: &Region,
            regions: &mut Vec<CompiledRegion>,
            raw_interps: &mut Vec<Vec<usize>>,
            pending_refs: &mut Vec<Option<String>>,
            id_to_index: &mut HashMap<String, usize>,
        ) -> usize {
            let idx = regions.len();
            id_to_index.insert(region.id.clone(), idx);
            regions.push(CompiledRegion {
                name: region.name.clone(),
                begin: region.begin.clone(),
                end: region.end.clone(),
                end_last_byte: region.end.as_bytes().last().copied(),
                interp: Vec::new(),
                interp_first_bytes: [false; 256],
                has_empty_begin_interp: false,
                missing_reference: None,
                tokenize: region.tokenize,
                allow_unclosed_region: region.allow_unclosed_region,
                global: region.global,
                singleline: region.singleline,
                ignore_escaped: region.ignore_escaped,
            });
            raw_interps.push(Vec::with_capacity(region.interp.len()));
            pending_refs.push(region.references.clone());

            let mut children = Vec::with_capacity(region.interp.len());
            for child in &region.interp {
                let child_idx = flatten(child, regions, raw_interps, pending_refs, id_to_index);
                children.push(child_idx);
            }
            raw_interps[idx] = children;
            idx
        }

        flatten(
            root,
            &mut regions,
            &mut raw_interps,
            &mut pending_refs,
            &mut id_to_index,
        );

        // Assign interpolations, resolving references against original child lists
        for idx in 0..regions.len() {
            if let Some(ref ref_name) = pending_refs[idx] {
                if let Some(&target_idx) = id_to_index.get(ref_name) {
                    regions[idx].interp = raw_interps[target_idx].clone();
                } else {
                    regions[idx].interp = raw_interps[idx].clone();
                    regions[idx].missing_reference = Some(ref_name.clone());
                }
            } else {
                regions[idx].interp = raw_interps[idx].clone();
            }
        }

        // Precompute first-byte lookup tables for fast O(1) rejection
        for idx in 0..regions.len() {
            let mut first_bytes = [false; 256];
            let mut has_empty = false;
            for &child_idx in &regions[idx].interp {
                if let Some(&first_byte) = regions[child_idx].begin.as_bytes().first() {
                    first_bytes[first_byte as usize] = true;
                } else {
                    has_empty = true;
                }
            }
            regions[idx].interp_first_bytes = first_bytes;
            regions[idx].has_empty_begin_interp = has_empty;
        }

        CompiledRegionTable { regions }
    }
}

pub(super) struct OpenRegion<'a> {
    pub name: &'a str,
    pub position: (usize, usize),
    pub start: usize,
}

struct StackEntry {
    region_idx: usize,
    position: (usize, usize),
    start: usize,
}

pub struct RegionHandler<'a> {
    table: &'a CompiledRegionTable,
    region_stack: Vec<StackEntry>,
}

impl<'a> RegionHandler<'a> {
    #[inline]
    pub fn new(table: &'a CompiledRegionTable) -> Self {
        let mut region_stack = Vec::with_capacity(8);
        region_stack.push(StackEntry {
            region_idx: 0,
            position: (1, 1),
            start: 0,
        });
        RegionHandler {
            table,
            region_stack,
        }
    }

    #[inline]
    pub fn get_region(&self) -> Option<&'a CompiledRegion> {
        self.region_stack
            .last()
            .map(|entry| &self.table.regions[entry.region_idx])
    }

    #[inline]
    pub fn into_unclosed_region(mut self) -> Option<OpenRegion<'a>> {
        let top = self.region_stack.pop()?;
        let region = &self.table.regions[top.region_idx];
        if region.allow_unclosed_region {
            None
        } else {
            Some(OpenRegion {
                name: region.name.as_str(),
                position: top.position,
                start: top.start,
            })
        }
    }

    #[inline]
    fn push_region(&mut self, region_idx: usize, reader: &Reader) {
        self.region_stack.push(StackEntry {
            region_idx,
            position: reader.get_position(),
            start: reader.get_index(),
        });
    }

    // Check where we are in code and open / close some region if matched
    #[inline]
    pub fn handle_region(&mut self, reader: &Reader) -> RegionReaction {
        if let Some(region) = self.get_region() {
            if let Some(child_idx) = self.match_region_by_begin(reader, region) {
                let candidate = &self.table.regions[child_idx];
                if let Some(ref missing) = candidate.missing_reference {
                    panic!("Could not find region with id '{}'", missing);
                }
                let tokenize = candidate.tokenize;
                self.push_region(child_idx, reader);
                return RegionReaction::Begin(tokenize);
            }

            if self.match_region_by_end(reader, region) {
                let tokenize = region.tokenize;
                self.region_stack.pop();
                return RegionReaction::End(tokenize);
            }
        }
        RegionReaction::Pass
    }

    #[inline]
    fn match_region_by_begin(&self, reader: &Reader, region: &CompiledRegion) -> Option<usize> {
        if region.interp.is_empty() {
            return None;
        }
        let cur_byte = reader.current_byte();
        if !region.interp_first_bytes[cur_byte as usize] && !region.has_empty_begin_interp {
            return None;
        }
        for &child_idx in &region.interp {
            let candidate = &self.table.regions[child_idx];
            if reader.starts_with(&candidate.begin) {
                return Some(child_idx);
            }
        }
        None
    }

    #[inline]
    fn match_region_by_end(&self, reader: &Reader, region: &CompiledRegion) -> bool {
        if region.global || self.region_stack.len() <= 1 {
            return false;
        }
        if let Some(last_byte) = region.end_last_byte {
            if reader.current_last_byte() != last_byte {
                return false;
            }
        }
        reader.ends_with(&region.end)
    }
}

#[cfg(test)]
mod test {
    use super::Reader;
    use super::{CompiledRegionTable, RegionHandler, RegionReaction};
    use crate::compiling_rules::Region;
    use crate::reg;

    #[test]
    fn match_region() {
        let lines = ["begin", "\\begin", "end"];
        let expected = vec![(0, String::from("begin")), (15, String::from("end"))];
        let code = lines.join(" ");
        let mut reader = Reader::new(&code);
        let region = reg![reg!(module as "Module literal" => {
            begin: "begin",
            end: "end"
        })];
        let table = CompiledRegionTable::new(&region);
        let mut rh = RegionHandler::new(&table);

        let mut result = vec![];
        let mut is_escaped = false;
        // Simulate matching regions
        while let Some(letter) = reader.next() {
            if is_escaped {
                is_escaped = !is_escaped && letter == '\\';
                continue;
            }

            let current = rh.get_region().unwrap();
            if let Some(begin_idx) = rh.match_region_by_begin(&reader, current) {
                rh.push_region(begin_idx, &reader);
                result.push((reader.get_index(), table.regions[begin_idx].begin.clone()));
            }
            let current = rh.get_region().unwrap();
            if rh.match_region_by_end(&reader, current) {
                result.push((reader.get_index(), current.end.clone()));
            }
            // Handle the escape key
            is_escaped = !is_escaped && letter == '\\';
        }
        assert_eq!(expected, result);
    }

    #[test]
    fn handle_region() {
        let lines = ["'My name is \\\\\\'{name}.\\\\'"];
        let expected = vec![0, 16, 21, 25];
        let code = lines.join("\n");
        let region = reg![reg!(string as "String literal" => {
            begin: "'",
            end: "'"
        } => [
            reg!(interp as "Interpolation" => {
                begin: "{",
                end: "}"
            })
        ])];
        let table = CompiledRegionTable::new(&region);
        let mut reader = Reader::new(&code);
        let mut rh = RegionHandler::new(&table);
        let mut result = vec![];
        let mut is_escaped = false;
        // Simulate matching regions
        while let Some(letter) = reader.next() {
            if is_escaped {
                is_escaped = !is_escaped && letter == '\\';
                continue;
            }

            let region_mutated = rh.handle_region(&reader);
            if let RegionReaction::Begin(_) | RegionReaction::End(_) = region_mutated {
                result.push(reader.get_index());
            }
            // Handle the escape key
            is_escaped = !is_escaped && letter == '\\';
        }
        assert_eq!(expected, result);
    }
}
