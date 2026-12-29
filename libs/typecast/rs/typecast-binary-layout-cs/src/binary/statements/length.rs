use typecast_binary_layout::LengthEncoding;
use typecast_cs::CsRequirementBuilder;
use typedef_cs::CsCode;
use typedef_schema::Length;

use super::{BinaryStatementBuilder, READER, WRITER};

impl BinaryStatementBuilder<'_, '_> {
    pub(super) fn write_length_encoded(
        &self,
        code: &mut CsCode,
        encoding: LengthEncoding,
        length: &str,
        requirement: Length,
    ) {
        let errors = self.codec.error_path();

        if matches!(encoding, LengthEncoding::Varuint) {
            if requirement.is_any() {
                code.write_line(format!("{WRITER}.WriteLength({length});"));
            } else {
                code.write_line(format!(
                    "{WRITER}.WriteValidatedLength({length}, {});",
                    CsRequirementBuilder::create_length_arguments(requirement)
                ));
            }

            return;
        }

        let len_local = self.create_local("len");

        code.write_line(format!("var {len_local} = {length};"));
        if !requirement.is_any() {
            code.write_line(format!(
                "{WRITER}.ValidateLength({len_local}, {});",
                CsRequirementBuilder::create_length_arguments(requirement)
            ));
        }

        match encoding {
            LengthEncoding::Exact(expected) => {
                code.write_block(format!("if ({len_local} != {expected})"), |code| {
                    code.write_line(format!(
                        "throw new global::{errors}.EncodeException(global::{errors}.EncodeFailure.OutOfRange);"
                    ));
                });
            }
            LengthEncoding::FixedU8 { min } => {
                let diff = if min == 0 {
                    len_local.clone()
                } else {
                    format!("({len_local} - {min})")
                };

                code.write_block(format!("if ((uint){diff} > 255u)"), |code| {
                    code.write_line(format!(
                        "throw new global::{errors}.EncodeException(global::{errors}.EncodeFailure.OutOfRange);"
                    ));
                });
                code.write_line(format!("{WRITER}.WriteU8((byte){diff});"));
            }
            LengthEncoding::FixedU16 { min } => {
                let diff = if min == 0 {
                    len_local.clone()
                } else {
                    format!("({len_local} - {min})")
                };

                code.write_block(format!("if ((uint){diff} > 65535u)"), |code| {
                    code.write_line(format!(
                        "throw new global::{errors}.EncodeException(global::{errors}.EncodeFailure.OutOfRange);"
                    ));
                });
                code.write_line(format!("{WRITER}.WriteFixed16((ushort){diff});"));
            }
            LengthEncoding::OffsetVaruint { min } => {
                code.write_block(format!("if ({len_local} < {min})"), |code| {
                    code.write_line(format!(
                        "throw new global::{errors}.EncodeException(global::{errors}.EncodeFailure.OutOfRange);"
                    ));
                });
                code.write_line(format!("{WRITER}.WriteLength({len_local} - {min});"));
            }
            LengthEncoding::Varuint => unreachable!(),
        }
    }

    pub(super) fn read_length_encoded(encoding: LengthEncoding, requirement: Length) -> String {
        if matches!(encoding, LengthEncoding::Varuint) {
            return if requirement.is_any() {
                format!("{READER}.ReadLength()")
            } else {
                format!(
                    "{READER}.ReadValidatedLength({})",
                    CsRequirementBuilder::create_length_arguments(requirement)
                )
            };
        }

        let raw = match encoding {
            LengthEncoding::Exact(expected) => format!("{expected}"),
            LengthEncoding::FixedU8 { min: 0 } => format!("(int){READER}.ReadU8()"),
            LengthEncoding::FixedU8 { min } => format!("((int){READER}.ReadU8() + {min})"),
            LengthEncoding::FixedU16 { min: 0 } => format!("(int){READER}.ReadFixed16()"),
            LengthEncoding::FixedU16 { min } => format!("((int){READER}.ReadFixed16() + {min})"),
            LengthEncoding::OffsetVaruint { min } => {
                format!("checked({READER}.ReadLength() + {min})")
            }
            LengthEncoding::Varuint => unreachable!(),
        };

        if !requirement.is_any() && !matches!(encoding, LengthEncoding::Exact(_)) {
            format!(
                "{READER}.ValidateLength({raw}, {})",
                CsRequirementBuilder::create_length_arguments(requirement)
            )
        } else {
            raw
        }
    }
}
