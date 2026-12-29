use duplex_protocol::{MessageMigration, MessageSegment};
use proc_macro2::TokenStream as TokenStream2;
use typedef_schema::{Direction, Rewrite, TypeShape};

use crate::migration::{MigrationBuilder, Side};

pub(in crate::migration) struct SegmentRewrite<'p, 'd> {
    pub(super) migration: &'p MessageMigration<'p, 'd>,
    pub(super) segment: MessageSegment,
    pub(super) direction: Direction,
    pub(super) rewrite: Option<Rewrite<&'p TypeShape<'d>>>,
}

impl<'a> MigrationBuilder<'a> {
    pub(in crate::migration) fn collect_segment_rewrites(&self) -> Vec<SegmentRewrite<'_, 'a>> {
        self.plan
            .messages
            .iter()
            .flat_map(|migration| {
                let segment_rewrite = SegmentRewrite {
                    migration,
                    segment: MessageSegment::Message,
                    direction: migration.message.direction,
                    rewrite: None,
                };
                let segments =
                    migration
                        .segments
                        .iter()
                        .map(move |(segment, migrate)| SegmentRewrite {
                            migration,
                            segment: *segment,
                            direction: migrate.direction,
                            rewrite: Some(*migrate),
                        });

                std::iter::once(segment_rewrite).chain(segments)
            })
            .collect()
    }

    pub(in crate::migration) fn select_side(&self, is_newer: bool) -> &Side<'a> {
        if is_newer {
            &self.newer_side
        } else {
            &self.older_side
        }
    }

    pub(in crate::migration) fn generate_types(
        &self,
        segment_rewrite: &SegmentRewrite<'_, '_>,
    ) -> (TokenStream2, TokenStream2) {
        let (from_side, to_side) = (
            self.select_side(segment_rewrite.direction.is_from_newer()),
            self.select_side(!segment_rewrite.direction.is_from_newer()),
        );

        match segment_rewrite.rewrite {
            None => {
                let message_rewrite = segment_rewrite.migration.message;

                (
                    from_side.generate_message_type(message_rewrite.from),
                    to_side.generate_message_type(message_rewrite.to),
                )
            }
            Some(migrate) => (
                from_side.types.rust().map_type(migrate.from),
                to_side.types.rust().map_type(migrate.to),
            ),
        }
    }
}
