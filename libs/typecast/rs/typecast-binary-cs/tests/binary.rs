use typecast_binary_cs::Binary;
use typecast_binary_layout::FlagWidth;
use typecast_binary_layout_cs::BinaryLayoutCodec;

#[test]
fn should_configure_binary_runtime_paths_and_byte_flag_width() {
    assert_eq!(Binary.error_path(), "Typeport.Typecast.Binary.Errors");
    assert_eq!(
        Binary.reader_path(),
        "Typeport.Typecast.Binary.Read.BinaryReader"
    );
    assert_eq!(
        Binary.writer_path(),
        "Typeport.Typecast.Binary.Write.BinaryWriter"
    );
    assert_eq!(Binary.flag_width(), FlagWidth::BYTE);
    assert_eq!(
        Binary.reader_parameter(),
        "global::Typeport.Typecast.Binary.Read.BinaryReader reader"
    );
    assert_eq!(
        Binary.writer_parameter(),
        "global::Typeport.Typecast.Binary.Write.BinaryWriter writer"
    );
}

#[test]
fn should_format_flag_units_and_presence_bytes_for_present_and_absent() {
    assert_eq!(
        Binary.format_flags_write(Some("flags0 | (body.X != null ? 2 : 0)")),
        "writer.WriteByte((byte)(flags0 | (body.X != null ? 2 : 0)));"
    );
    assert_eq!(Binary.format_flags_write(None), "writer.WriteByte(0);");
    assert_eq!(Binary.format_presence_write(true), "writer.WriteByte(1);");
    assert_eq!(Binary.format_presence_write(false), "writer.WriteByte(0);");
}
