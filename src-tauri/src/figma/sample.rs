//! Built-in authentic binary `.fig` (ZIP + Deflate + Kiwi schema + Message) generator
//! for instant zero-friction demo workspaces and round-trip parser verification tests.

use crate::error::AppResult;
use crate::figma::compat::{
    build_figma_meta_json, generate_fallback_thumbnail_png, normalize_node_changes_for_real_figma,
};
use crate::figma::kiwi::{
    encode_binary_schema, encode_message, DefKind, KiwiDefinition, KiwiField, KiwiSchema,
};
use flate2::write::DeflateEncoder;
use flate2::Compression;
use serde_json::{json, Value};
use std::io::{Cursor, Write};
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

/// Build an authentic Figma-compatible Kiwi schema matching real Figma's C++/WASM compiled
/// structs, enums, and messages (zero Struct/Message or String/Enum type collisions).
pub fn build_figma_compatible_schema() -> KiwiSchema {
    // Definition indices:
    //  0: MessageType (Enum)
    //  1: NodePhase (Enum)
    //  2: NodeType (Enum)
    //  3: PaintType (Enum)
    //  4: BlendMode (Enum)
    //  5: ImageScaleMode (Enum)
    //  6: WindingRule (Enum)
    //  7: StrokeAlign (Enum)
    //  8: StackMode (Enum)
    //  9: StackJustify (Enum)
    // 10: StackAlign (Enum)
    // 11: StackSize (Enum)
    // 12: StackWrap (Enum)
    // 13: StackPositioning (Enum)
    // 14: TextAlignHorizontal (Enum)
    // 15: TextAlignVertical (Enum)
    // 16: TextAutoResize (Enum)
    // 17: NumberUnits (Enum)
    // 18: EffectType (Enum)
    // 19: VariableDataType (Enum)
    // 20: VariableResolvedDataType (Enum)
    // 21: GUID (Struct)
    // 22: ParentIndex (Struct)
    // 23: Vector (Struct)
    // 24: Matrix (Struct)
    // 25: Color (Struct)
    // 26: ColorStop (Struct)
    // 27: FontName (Struct)
    // 28: Number (Struct)
    // 29: Image (Message)
    // 30: Path (Message)
    // 31: Blob (Message)
    // 32: Paint (Message)
    // 33: Effect (Message)
    // 34: TextData (Message)
    // 35: SymbolData (Message)
    // 36: VariableSetID (Message)
    // 37: VariableDataValue (Message)
    // 38: VariableData (Message)
    // 39: VariableSetMode (Message)
    // 40: VariableDataValuesEntry (Message)
    // 41: NodeChange (Message)
    // 42: VariableDataValues (Message)
    // 43: Message (Message)
    KiwiSchema {
        definitions: vec![
            // 0: MessageType
            KiwiDefinition {
                name: "MessageType".into(),
                kind: DefKind::Enum,
                fields: vec![
                    KiwiField { name: "JOIN_START".into(), type_id: 0, is_array: false, value: 0 },
                    KiwiField { name: "NODE_CHANGES".into(), type_id: 0, is_array: false, value: 1 },
                    KiwiField { name: "USER_CHANGES".into(), type_id: 0, is_array: false, value: 2 },
                    KiwiField { name: "JOIN_END".into(), type_id: 0, is_array: false, value: 3 },
                    KiwiField { name: "SIGNAL".into(), type_id: 0, is_array: false, value: 4 },
                    KiwiField { name: "STYLE".into(), type_id: 0, is_array: false, value: 5 },
                    KiwiField { name: "STYLE_SET".into(), type_id: 0, is_array: false, value: 6 },
                ],
            },
            // 1: NodePhase
            KiwiDefinition {
                name: "NodePhase".into(),
                kind: DefKind::Enum,
                fields: vec![
                    KiwiField { name: "CREATED".into(), type_id: 0, is_array: false, value: 0 },
                    KiwiField { name: "REMOVED".into(), type_id: 0, is_array: false, value: 1 },
                ],
            },
            // 2: NodeType
            KiwiDefinition {
                name: "NodeType".into(),
                kind: DefKind::Enum,
                fields: vec![
                    KiwiField { name: "NONE".into(), type_id: 0, is_array: false, value: 0 },
                    KiwiField { name: "DOCUMENT".into(), type_id: 0, is_array: false, value: 1 },
                    KiwiField { name: "CANVAS".into(), type_id: 0, is_array: false, value: 2 },
                    KiwiField { name: "GROUP".into(), type_id: 0, is_array: false, value: 3 },
                    KiwiField { name: "FRAME".into(), type_id: 0, is_array: false, value: 4 },
                    KiwiField { name: "BOOLEAN_OPERATION".into(), type_id: 0, is_array: false, value: 5 },
                    KiwiField { name: "VECTOR".into(), type_id: 0, is_array: false, value: 6 },
                    KiwiField { name: "STAR".into(), type_id: 0, is_array: false, value: 7 },
                    KiwiField { name: "LINE".into(), type_id: 0, is_array: false, value: 8 },
                    KiwiField { name: "ELLIPSE".into(), type_id: 0, is_array: false, value: 9 },
                    KiwiField { name: "REGULAR_POLYGON".into(), type_id: 0, is_array: false, value: 10 },
                    KiwiField { name: "RECTANGLE".into(), type_id: 0, is_array: false, value: 11 },
                    KiwiField { name: "TEXT".into(), type_id: 0, is_array: false, value: 12 },
                    KiwiField { name: "SLICE".into(), type_id: 0, is_array: false, value: 13 },
                    KiwiField { name: "SYMBOL".into(), type_id: 0, is_array: false, value: 14 },
                    KiwiField { name: "INSTANCE".into(), type_id: 0, is_array: false, value: 15 },
                    KiwiField { name: "ROUNDED_RECTANGLE".into(), type_id: 0, is_array: false, value: 16 },
                    KiwiField { name: "SECTION".into(), type_id: 0, is_array: false, value: 24 },
                    KiwiField { name: "VARIABLE".into(), type_id: 0, is_array: false, value: 27 },
                    KiwiField { name: "VARIABLE_SET".into(), type_id: 0, is_array: false, value: 28 },
                ],
            },
            // 3: PaintType
            KiwiDefinition {
                name: "PaintType".into(),
                kind: DefKind::Enum,
                fields: vec![
                    KiwiField { name: "SOLID".into(), type_id: 0, is_array: false, value: 0 },
                    KiwiField { name: "GRADIENT_LINEAR".into(), type_id: 0, is_array: false, value: 1 },
                    KiwiField { name: "GRADIENT_RADIAL".into(), type_id: 0, is_array: false, value: 2 },
                    KiwiField { name: "GRADIENT_ANGULAR".into(), type_id: 0, is_array: false, value: 3 },
                    KiwiField { name: "GRADIENT_DIAMOND".into(), type_id: 0, is_array: false, value: 4 },
                    KiwiField { name: "IMAGE".into(), type_id: 0, is_array: false, value: 5 },
                    KiwiField { name: "EMOJI".into(), type_id: 0, is_array: false, value: 6 },
                ],
            },
            // 4: BlendMode
            KiwiDefinition {
                name: "BlendMode".into(),
                kind: DefKind::Enum,
                fields: vec![
                    KiwiField { name: "PASS_THROUGH".into(), type_id: 0, is_array: false, value: 0 },
                    KiwiField { name: "NORMAL".into(), type_id: 0, is_array: false, value: 1 },
                    KiwiField { name: "DARKEN".into(), type_id: 0, is_array: false, value: 2 },
                    KiwiField { name: "MULTIPLY".into(), type_id: 0, is_array: false, value: 3 },
                    KiwiField { name: "LINEAR_BURN".into(), type_id: 0, is_array: false, value: 4 },
                    KiwiField { name: "COLOR_BURN".into(), type_id: 0, is_array: false, value: 5 },
                    KiwiField { name: "LIGHTEN".into(), type_id: 0, is_array: false, value: 6 },
                    KiwiField { name: "SCREEN".into(), type_id: 0, is_array: false, value: 7 },
                    KiwiField { name: "LINEAR_DODGE".into(), type_id: 0, is_array: false, value: 8 },
                    KiwiField { name: "COLOR_DODGE".into(), type_id: 0, is_array: false, value: 9 },
                    KiwiField { name: "OVERLAY".into(), type_id: 0, is_array: false, value: 10 },
                    KiwiField { name: "SOFT_LIGHT".into(), type_id: 0, is_array: false, value: 11 },
                    KiwiField { name: "HARD_LIGHT".into(), type_id: 0, is_array: false, value: 12 },
                    KiwiField { name: "DIFFERENCE".into(), type_id: 0, is_array: false, value: 13 },
                    KiwiField { name: "EXCLUSION".into(), type_id: 0, is_array: false, value: 14 },
                    KiwiField { name: "HUE".into(), type_id: 0, is_array: false, value: 15 },
                    KiwiField { name: "SATURATION".into(), type_id: 0, is_array: false, value: 16 },
                    KiwiField { name: "COLOR".into(), type_id: 0, is_array: false, value: 17 },
                    KiwiField { name: "LUMINOSITY".into(), type_id: 0, is_array: false, value: 18 },
                ],
            },
            // 5: ImageScaleMode
            KiwiDefinition {
                name: "ImageScaleMode".into(),
                kind: DefKind::Enum,
                fields: vec![
                    KiwiField { name: "STRETCH".into(), type_id: 0, is_array: false, value: 0 },
                    KiwiField { name: "FIT".into(), type_id: 0, is_array: false, value: 1 },
                    KiwiField { name: "FILL".into(), type_id: 0, is_array: false, value: 2 },
                    KiwiField { name: "TILE".into(), type_id: 0, is_array: false, value: 3 },
                ],
            },
            // 6: WindingRule
            KiwiDefinition {
                name: "WindingRule".into(),
                kind: DefKind::Enum,
                fields: vec![
                    KiwiField { name: "ODD".into(), type_id: 0, is_array: false, value: 0 },
                    KiwiField { name: "NONZERO".into(), type_id: 0, is_array: false, value: 1 },
                ],
            },
            // 7: StrokeAlign
            KiwiDefinition {
                name: "StrokeAlign".into(),
                kind: DefKind::Enum,
                fields: vec![
                    KiwiField { name: "CENTER".into(), type_id: 0, is_array: false, value: 0 },
                    KiwiField { name: "INSIDE".into(), type_id: 0, is_array: false, value: 1 },
                    KiwiField { name: "OUTSIDE".into(), type_id: 0, is_array: false, value: 2 },
                ],
            },
            // 8: StackMode
            KiwiDefinition {
                name: "StackMode".into(),
                kind: DefKind::Enum,
                fields: vec![
                    KiwiField { name: "NONE".into(), type_id: 0, is_array: false, value: 0 },
                    KiwiField { name: "HORIZONTAL".into(), type_id: 0, is_array: false, value: 1 },
                    KiwiField { name: "VERTICAL".into(), type_id: 0, is_array: false, value: 2 },
                ],
            },
            // 9: StackJustify
            KiwiDefinition {
                name: "StackJustify".into(),
                kind: DefKind::Enum,
                fields: vec![
                    KiwiField { name: "MIN".into(), type_id: 0, is_array: false, value: 0 },
                    KiwiField { name: "CENTER".into(), type_id: 0, is_array: false, value: 1 },
                    KiwiField { name: "MAX".into(), type_id: 0, is_array: false, value: 2 },
                    KiwiField { name: "SPACE_EVENLY".into(), type_id: 0, is_array: false, value: 3 },
                    KiwiField { name: "SPACE_BETWEEN".into(), type_id: 0, is_array: false, value: 4 },
                ],
            },
            // 10: StackAlign
            KiwiDefinition {
                name: "StackAlign".into(),
                kind: DefKind::Enum,
                fields: vec![
                    KiwiField { name: "MIN".into(), type_id: 0, is_array: false, value: 0 },
                    KiwiField { name: "CENTER".into(), type_id: 0, is_array: false, value: 1 },
                    KiwiField { name: "MAX".into(), type_id: 0, is_array: false, value: 2 },
                    KiwiField { name: "BASELINE".into(), type_id: 0, is_array: false, value: 3 },
                ],
            },
            // 11: StackSize
            KiwiDefinition {
                name: "StackSize".into(),
                kind: DefKind::Enum,
                fields: vec![
                    KiwiField { name: "FIXED".into(), type_id: 0, is_array: false, value: 0 },
                    KiwiField { name: "RESIZE_TO_FIT".into(), type_id: 0, is_array: false, value: 1 },
                    KiwiField { name: "RESIZE_TO_FIT_WITH_IMPLICIT_SIZE".into(), type_id: 0, is_array: false, value: 2 },
                ],
            },
            // 12: StackWrap
            KiwiDefinition {
                name: "StackWrap".into(),
                kind: DefKind::Enum,
                fields: vec![
                    KiwiField { name: "NO_WRAP".into(), type_id: 0, is_array: false, value: 0 },
                    KiwiField { name: "WRAP".into(), type_id: 0, is_array: false, value: 1 },
                ],
            },
            // 13: StackPositioning
            KiwiDefinition {
                name: "StackPositioning".into(),
                kind: DefKind::Enum,
                fields: vec![
                    KiwiField { name: "AUTO".into(), type_id: 0, is_array: false, value: 0 },
                    KiwiField { name: "ABSOLUTE".into(), type_id: 0, is_array: false, value: 1 },
                ],
            },
            // 14: TextAlignHorizontal
            KiwiDefinition {
                name: "TextAlignHorizontal".into(),
                kind: DefKind::Enum,
                fields: vec![
                    KiwiField { name: "LEFT".into(), type_id: 0, is_array: false, value: 0 },
                    KiwiField { name: "CENTER".into(), type_id: 0, is_array: false, value: 1 },
                    KiwiField { name: "RIGHT".into(), type_id: 0, is_array: false, value: 2 },
                    KiwiField { name: "JUSTIFIED".into(), type_id: 0, is_array: false, value: 3 },
                ],
            },
            // 15: TextAlignVertical
            KiwiDefinition {
                name: "TextAlignVertical".into(),
                kind: DefKind::Enum,
                fields: vec![
                    KiwiField { name: "TOP".into(), type_id: 0, is_array: false, value: 0 },
                    KiwiField { name: "CENTER".into(), type_id: 0, is_array: false, value: 1 },
                    KiwiField { name: "BOTTOM".into(), type_id: 0, is_array: false, value: 2 },
                ],
            },
            // 16: TextAutoResize
            KiwiDefinition {
                name: "TextAutoResize".into(),
                kind: DefKind::Enum,
                fields: vec![
                    KiwiField { name: "NONE".into(), type_id: 0, is_array: false, value: 0 },
                    KiwiField { name: "WIDTH_AND_HEIGHT".into(), type_id: 0, is_array: false, value: 1 },
                    KiwiField { name: "HEIGHT".into(), type_id: 0, is_array: false, value: 2 },
                ],
            },
            // 17: NumberUnits
            KiwiDefinition {
                name: "NumberUnits".into(),
                kind: DefKind::Enum,
                fields: vec![
                    KiwiField { name: "RAW".into(), type_id: 0, is_array: false, value: 0 },
                    KiwiField { name: "PIXELS".into(), type_id: 0, is_array: false, value: 1 },
                    KiwiField { name: "PERCENT".into(), type_id: 0, is_array: false, value: 2 },
                ],
            },
            // 18: EffectType
            KiwiDefinition {
                name: "EffectType".into(),
                kind: DefKind::Enum,
                fields: vec![
                    KiwiField { name: "INNER_SHADOW".into(), type_id: 0, is_array: false, value: 0 },
                    KiwiField { name: "DROP_SHADOW".into(), type_id: 0, is_array: false, value: 1 },
                    KiwiField { name: "FOREGROUND_BLUR".into(), type_id: 0, is_array: false, value: 2 },
                    KiwiField { name: "BACKGROUND_BLUR".into(), type_id: 0, is_array: false, value: 3 },
                ],
            },
            // 19: VariableDataType
            KiwiDefinition {
                name: "VariableDataType".into(),
                kind: DefKind::Enum,
                fields: vec![
                    KiwiField { name: "BOOLEAN".into(), type_id: 0, is_array: false, value: 0 },
                    KiwiField { name: "FLOAT".into(), type_id: 0, is_array: false, value: 1 },
                    KiwiField { name: "STRING".into(), type_id: 0, is_array: false, value: 2 },
                    KiwiField { name: "ALIAS".into(), type_id: 0, is_array: false, value: 3 },
                    KiwiField { name: "COLOR".into(), type_id: 0, is_array: false, value: 4 },
                    KiwiField { name: "EXPRESSION".into(), type_id: 0, is_array: false, value: 5 },
                    KiwiField { name: "TEXT".into(), type_id: 0, is_array: false, value: 6 },
                ],
            },
            // 20: VariableResolvedDataType
            KiwiDefinition {
                name: "VariableResolvedDataType".into(),
                kind: DefKind::Enum,
                fields: vec![
                    KiwiField { name: "BOOLEAN".into(), type_id: 0, is_array: false, value: 0 },
                    KiwiField { name: "FLOAT".into(), type_id: 0, is_array: false, value: 1 },
                    KiwiField { name: "STRING".into(), type_id: 0, is_array: false, value: 2 },
                    KiwiField { name: "COLOR".into(), type_id: 0, is_array: false, value: 4 },
                ],
            },
            // 21: GUID (Struct)
            KiwiDefinition {
                name: "GUID".into(),
                kind: DefKind::Struct,
                fields: vec![
                    KiwiField { name: "sessionID".into(), type_id: -4, is_array: false, value: 1 },
                    KiwiField { name: "localID".into(), type_id: -4, is_array: false, value: 2 },
                ],
            },
            // 22: ParentIndex (Struct)
            KiwiDefinition {
                name: "ParentIndex".into(),
                kind: DefKind::Struct,
                fields: vec![
                    KiwiField { name: "guid".into(), type_id: 21, is_array: false, value: 1 },
                    KiwiField { name: "position".into(), type_id: -6, is_array: false, value: 2 },
                ],
            },
            // 23: Vector (Struct)
            KiwiDefinition {
                name: "Vector".into(),
                kind: DefKind::Struct,
                fields: vec![
                    KiwiField { name: "x".into(), type_id: -5, is_array: false, value: 1 },
                    KiwiField { name: "y".into(), type_id: -5, is_array: false, value: 2 },
                ],
            },
            // 24: Matrix (Struct)
            KiwiDefinition {
                name: "Matrix".into(),
                kind: DefKind::Struct,
                fields: vec![
                    KiwiField { name: "m00".into(), type_id: -5, is_array: false, value: 1 },
                    KiwiField { name: "m01".into(), type_id: -5, is_array: false, value: 2 },
                    KiwiField { name: "m02".into(), type_id: -5, is_array: false, value: 3 },
                    KiwiField { name: "m10".into(), type_id: -5, is_array: false, value: 4 },
                    KiwiField { name: "m11".into(), type_id: -5, is_array: false, value: 5 },
                    KiwiField { name: "m12".into(), type_id: -5, is_array: false, value: 6 },
                ],
            },
            // 25: Color (Struct)
            KiwiDefinition {
                name: "Color".into(),
                kind: DefKind::Struct,
                fields: vec![
                    KiwiField { name: "r".into(), type_id: -5, is_array: false, value: 1 },
                    KiwiField { name: "g".into(), type_id: -5, is_array: false, value: 2 },
                    KiwiField { name: "b".into(), type_id: -5, is_array: false, value: 3 },
                    KiwiField { name: "a".into(), type_id: -5, is_array: false, value: 4 },
                ],
            },
            // 26: ColorStop (Struct — real Figma requires Struct, NOT Message!)
            KiwiDefinition {
                name: "ColorStop".into(),
                kind: DefKind::Struct,
                fields: vec![
                    KiwiField { name: "color".into(), type_id: 25, is_array: false, value: 1 },
                    KiwiField { name: "position".into(), type_id: -5, is_array: false, value: 2 },
                ],
            },
            // 27: FontName (Struct — real Figma requires all 3 fields: family, style, postscript!)
            KiwiDefinition {
                name: "FontName".into(),
                kind: DefKind::Struct,
                fields: vec![
                    KiwiField { name: "family".into(), type_id: -6, is_array: false, value: 1 },
                    KiwiField { name: "style".into(), type_id: -6, is_array: false, value: 2 },
                    KiwiField { name: "postscript".into(), type_id: -6, is_array: false, value: 3 },
                ],
            },
            // 28: Number (Struct — real Figma requires 2 fields: value + NumberUnits units!)
            KiwiDefinition {
                name: "Number".into(),
                kind: DefKind::Struct,
                fields: vec![
                    KiwiField { name: "value".into(), type_id: -5, is_array: false, value: 1 },
                    KiwiField { name: "units".into(), type_id: 17, is_array: false, value: 2 },
                ],
            },
            // 29: Image (Message — real Figma uses byte[] SHA-1 hash!)
            KiwiDefinition {
                name: "Image".into(),
                kind: DefKind::Message,
                fields: vec![
                    KiwiField { name: "hash".into(), type_id: -2, is_array: true, value: 1 },
                    KiwiField { name: "name".into(), type_id: -6, is_array: false, value: 2 },
                ],
            },
            // 30: Path (Message — real Figma fillGeometry / strokeGeometry!)
            KiwiDefinition {
                name: "Path".into(),
                kind: DefKind::Message,
                fields: vec![
                    KiwiField { name: "windingRule".into(), type_id: 6, is_array: false, value: 1 },
                    KiwiField { name: "commandsBlob".into(), type_id: -4, is_array: false, value: 2 },
                    KiwiField { name: "styleID".into(), type_id: -4, is_array: false, value: 3 },
                ],
            },
            // 31: Blob (Message)
            KiwiDefinition {
                name: "Blob".into(),
                kind: DefKind::Message,
                fields: vec![
                    KiwiField { name: "bytes".into(), type_id: -2, is_array: true, value: 1 },
                ],
            },
            // 32: Paint (Message)
            KiwiDefinition {
                name: "Paint".into(),
                kind: DefKind::Message,
                fields: vec![
                    KiwiField { name: "type".into(), type_id: 3, is_array: false, value: 1 },
                    KiwiField { name: "color".into(), type_id: 25, is_array: false, value: 2 },
                    KiwiField { name: "opacity".into(), type_id: -5, is_array: false, value: 3 },
                    KiwiField { name: "visible".into(), type_id: -1, is_array: false, value: 4 },
                    KiwiField { name: "blendMode".into(), type_id: 4, is_array: false, value: 5 },
                    KiwiField { name: "stops".into(), type_id: 26, is_array: true, value: 6 },
                    KiwiField { name: "transform".into(), type_id: 24, is_array: false, value: 7 },
                    KiwiField { name: "image".into(), type_id: 29, is_array: false, value: 8 },
                    KiwiField { name: "imageScaleMode".into(), type_id: 5, is_array: false, value: 9 },
                    // FigForge semantic token hint (unknown field safely ignored by Figma Kiwi)
                    KiwiField { name: "boundVariable".into(), type_id: -6, is_array: false, value: 99 },
                ],
            },
            // 33: Effect (Message)
            KiwiDefinition {
                name: "Effect".into(),
                kind: DefKind::Message,
                fields: vec![
                    KiwiField { name: "type".into(), type_id: 18, is_array: false, value: 1 },
                    KiwiField { name: "color".into(), type_id: 25, is_array: false, value: 2 },
                    KiwiField { name: "offset".into(), type_id: 23, is_array: false, value: 3 },
                    KiwiField { name: "radius".into(), type_id: -5, is_array: false, value: 4 },
                    KiwiField { name: "visible".into(), type_id: -1, is_array: false, value: 5 },
                    KiwiField { name: "blendMode".into(), type_id: 4, is_array: false, value: 6 },
                    KiwiField { name: "spread".into(), type_id: -5, is_array: false, value: 7 },
                    KiwiField { name: "showShadowBehindNode".into(), type_id: -1, is_array: false, value: 8 },
                ],
            },
            // 34: TextData (Message — real Figma uses NodeChange[] for styleOverrideTable!)
            KiwiDefinition {
                name: "TextData".into(),
                kind: DefKind::Message,
                fields: vec![
                    KiwiField { name: "characters".into(), type_id: -6, is_array: false, value: 1 },
                    KiwiField { name: "characterStyleIDs".into(), type_id: -4, is_array: true, value: 2 },
                    KiwiField { name: "styleOverrideTable".into(), type_id: 41, is_array: true, value: 3 },
                ],
            },
            // 35: SymbolData (Message — real Figma uses NodeChange[] for symbolOverrides!)
            KiwiDefinition {
                name: "SymbolData".into(),
                kind: DefKind::Message,
                fields: vec![
                    KiwiField { name: "symbolID".into(), type_id: 21, is_array: false, value: 1 },
                    KiwiField { name: "symbolOverrides".into(), type_id: 41, is_array: true, value: 2 },
                ],
            },
            // 36: VariableSetID (Message)
            KiwiDefinition {
                name: "VariableSetID".into(),
                kind: DefKind::Message,
                fields: vec![
                    KiwiField { name: "guid".into(), type_id: 21, is_array: false, value: 1 },
                ],
            },
            // 37: VariableDataValue (Message)
            KiwiDefinition {
                name: "VariableDataValue".into(),
                kind: DefKind::Message,
                fields: vec![
                    KiwiField { name: "boolValue".into(), type_id: -1, is_array: false, value: 1 },
                    KiwiField { name: "floatValue".into(), type_id: -5, is_array: false, value: 2 },
                    KiwiField { name: "textValue".into(), type_id: -6, is_array: false, value: 3 },
                    KiwiField { name: "colorValue".into(), type_id: 25, is_array: false, value: 5 },
                ],
            },
            // 38: VariableData (Message)
            KiwiDefinition {
                name: "VariableData".into(),
                kind: DefKind::Message,
                fields: vec![
                    KiwiField { name: "value".into(), type_id: 37, is_array: false, value: 1 },
                    KiwiField { name: "dataType".into(), type_id: 19, is_array: false, value: 2 },
                    KiwiField { name: "resolvedDataType".into(), type_id: 20, is_array: false, value: 3 },
                ],
            },
            // 39: VariableSetMode (Message — real Figma uses GUID id!)
            KiwiDefinition {
                name: "VariableSetMode".into(),
                kind: DefKind::Message,
                fields: vec![
                    KiwiField { name: "id".into(), type_id: 21, is_array: false, value: 1 },
                    KiwiField { name: "name".into(), type_id: -6, is_array: false, value: 2 },
                ],
            },
            // 40: VariableDataValuesEntry (Message — real Figma uses GUID modeID!)
            KiwiDefinition {
                name: "VariableDataValuesEntry".into(),
                kind: DefKind::Message,
                fields: vec![
                    KiwiField { name: "modeID".into(), type_id: 21, is_array: false, value: 1 },
                    KiwiField { name: "variableData".into(), type_id: 38, is_array: false, value: 2 },
                ],
            },
            // 41: NodeChange (Message)
            KiwiDefinition {
                name: "NodeChange".into(),
                kind: DefKind::Message,
                fields: vec![
                    KiwiField { name: "guid".into(), type_id: 21, is_array: false, value: 1 },
                    KiwiField { name: "phase".into(), type_id: 1, is_array: false, value: 2 },
                    KiwiField { name: "parentIndex".into(), type_id: 22, is_array: false, value: 3 },
                    KiwiField { name: "type".into(), type_id: 2, is_array: false, value: 4 },
                    KiwiField { name: "name".into(), type_id: -6, is_array: false, value: 5 },
                    KiwiField { name: "visible".into(), type_id: -1, is_array: false, value: 6 },
                    KiwiField { name: "locked".into(), type_id: -1, is_array: false, value: 7 },
                    KiwiField { name: "opacity".into(), type_id: -5, is_array: false, value: 8 },
                    KiwiField { name: "blendMode".into(), type_id: 4, is_array: false, value: 9 },
                    KiwiField { name: "size".into(), type_id: 23, is_array: false, value: 10 },
                    KiwiField { name: "transform".into(), type_id: 24, is_array: false, value: 11 },
                    KiwiField { name: "fillPaints".into(), type_id: 32, is_array: true, value: 12 },
                    KiwiField { name: "strokePaints".into(), type_id: 32, is_array: true, value: 13 },
                    KiwiField { name: "strokeWeight".into(), type_id: -5, is_array: false, value: 14 },
                    KiwiField { name: "strokeAlign".into(), type_id: 7, is_array: false, value: 15 },
                    KiwiField { name: "cornerRadius".into(), type_id: -5, is_array: false, value: 16 },
                    KiwiField { name: "effects".into(), type_id: 33, is_array: true, value: 17 },
                    KiwiField { name: "fillGeometry".into(), type_id: 30, is_array: true, value: 18 },
                    KiwiField { name: "strokeGeometry".into(), type_id: 30, is_array: true, value: 19 },
                    KiwiField { name: "mask".into(), type_id: -1, is_array: false, value: 20 },
                    KiwiField { name: "frameMaskDisabled".into(), type_id: -1, is_array: false, value: 21 },
                    KiwiField { name: "internalOnly".into(), type_id: -1, is_array: false, value: 22 },
                    KiwiField { name: "backgroundColor".into(), type_id: 25, is_array: false, value: 23 },
                    KiwiField { name: "backgroundEnabled".into(), type_id: -1, is_array: false, value: 24 },
                    KiwiField { name: "stackMode".into(), type_id: 8, is_array: false, value: 25 },
                    KiwiField { name: "stackSpacing".into(), type_id: -5, is_array: false, value: 26 },
                    KiwiField { name: "stackHorizontalPadding".into(), type_id: -5, is_array: false, value: 27 },
                    KiwiField { name: "stackVerticalPadding".into(), type_id: -5, is_array: false, value: 28 },
                    KiwiField { name: "stackPaddingRight".into(), type_id: -5, is_array: false, value: 29 },
                    KiwiField { name: "stackPaddingBottom".into(), type_id: -5, is_array: false, value: 30 },
                    KiwiField { name: "stackPrimaryAlignItems".into(), type_id: 9, is_array: false, value: 31 },
                    KiwiField { name: "stackCounterAlignItems".into(), type_id: 10, is_array: false, value: 32 },
                    KiwiField { name: "stackPrimarySizing".into(), type_id: 11, is_array: false, value: 33 },
                    KiwiField { name: "stackCounterSizing".into(), type_id: 11, is_array: false, value: 34 },
                    KiwiField { name: "stackWrap".into(), type_id: 12, is_array: false, value: 35 },
                    KiwiField { name: "stackPositioning".into(), type_id: 13, is_array: false, value: 36 },
                    KiwiField { name: "textData".into(), type_id: 34, is_array: false, value: 37 },
                    KiwiField { name: "fontName".into(), type_id: 27, is_array: false, value: 38 },
                    KiwiField { name: "fontSize".into(), type_id: -5, is_array: false, value: 39 },
                    KiwiField { name: "lineHeight".into(), type_id: 28, is_array: false, value: 40 },
                    KiwiField { name: "textAlignHorizontal".into(), type_id: 14, is_array: false, value: 41 },
                    KiwiField { name: "textAlignVertical".into(), type_id: 15, is_array: false, value: 42 },
                    KiwiField { name: "textAutoResize".into(), type_id: 16, is_array: false, value: 43 },
                    KiwiField { name: "styleID".into(), type_id: -4, is_array: false, value: 44 },
                    KiwiField { name: "symbolData".into(), type_id: 35, is_array: false, value: 45 },
                    KiwiField { name: "componentKey".into(), type_id: -6, is_array: false, value: 46 },
                    KiwiField { name: "isStateGroup".into(), type_id: -1, is_array: false, value: 47 },
                    KiwiField { name: "description".into(), type_id: -6, is_array: false, value: 48 },
                    KiwiField { name: "variableSetID".into(), type_id: 36, is_array: false, value: 49 },
                    KiwiField { name: "variableResolvedType".into(), type_id: 20, is_array: false, value: 50 },
                    KiwiField { name: "variableSetModes".into(), type_id: 39, is_array: true, value: 51 },
                    KiwiField { name: "variableDataValues".into(), type_id: 42, is_array: false, value: 52 },
                    KiwiField { name: "variableData".into(), type_id: 38, is_array: false, value: 53 },
                    // FigForge non-colliding metadata (safely skipped by real Figma's Kiwi reader)
                    KiwiField { name: "figforgeRole".into(), type_id: -6, is_array: false, value: 98 },
                    KiwiField { name: "figforgeSymbolId".into(), type_id: -6, is_array: false, value: 99 },
                ],
            },
            // 42: VariableDataValues (Message)
            KiwiDefinition {
                name: "VariableDataValues".into(),
                kind: DefKind::Message,
                fields: vec![
                    KiwiField { name: "entries".into(), type_id: 40, is_array: true, value: 1 },
                ],
            },
            // 43: Message (Root Message — real Figma requires type=NODE_CHANGES, sessionID, ackID!)
            KiwiDefinition {
                name: "Message".into(),
                kind: DefKind::Message,
                fields: vec![
                    KiwiField { name: "type".into(), type_id: 0, is_array: false, value: 1 },
                    KiwiField { name: "sessionID".into(), type_id: -4, is_array: false, value: 2 },
                    KiwiField { name: "ackID".into(), type_id: -4, is_array: false, value: 3 },
                    KiwiField { name: "nodeChanges".into(), type_id: 41, is_array: true, value: 4 },
                    KiwiField { name: "blobs".into(), type_id: 31, is_array: true, value: 10 },
                ],
            },
        ],
    }
}

fn package_fig_zip(file_name: &str, node_changes: Value) -> AppResult<Vec<u8>> {
    package_fig_zip_rich(file_name, node_changes, json!([]), &[])
}

pub fn package_fig_zip_rich(
    file_name: &str,
    node_changes: Value,
    blobs: Value,
    extra_assets: &[(&str, &[u8])],
) -> AppResult<Vec<u8>> {
    let schema = build_figma_compatible_schema();
    let raw_nodes = node_changes.as_array().cloned().unwrap_or_default();
    let normalized_nodes = normalize_node_changes_for_real_figma(&raw_nodes);

    let bin_schema = encode_binary_schema(&schema);
    let bin_msg = encode_message(
        &schema,
        "Message",
        &json!({
            "type": "NODE_CHANGES",
            "sessionID": 0,
            "ackID": 0,
            "nodeChanges": normalized_nodes,
            "blobs": blobs
        }),
    )?;

    // Chunk 0: Raw DEFLATE compressed Kiwi schema
    let mut enc_schema = DeflateEncoder::new(Vec::new(), Compression::default());
    enc_schema.write_all(&bin_schema)?;
    let schema_deflated = enc_schema.finish()?;

    // Chunk 1: Zstandard compressed Message payload (modern Figma native format)
    let msg_zstd = zstd::stream::encode_all(Cursor::new(&bin_msg), 3)?;

    let mut canvas = Vec::new();
    canvas.extend_from_slice(b"fig-kiwi");
    canvas.extend_from_slice(&20u32.to_le_bytes());
    canvas.extend_from_slice(&(schema_deflated.len() as u32).to_le_bytes());
    canvas.extend_from_slice(&schema_deflated);
    canvas.extend_from_slice(&(msg_zstd.len() as u32).to_le_bytes());
    canvas.extend_from_slice(&msg_zstd);

    let mut cursor = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut cursor);
        let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

        zip.start_file("canvas.fig", opts)?;
        zip.write_all(&canvas)?;

        zip.start_file("meta.json", opts)?;
        zip.write_all(&build_figma_meta_json(file_name))?;

        let has_custom_thumb = extra_assets.iter().any(|(p, _)| *p == "thumbnail.png");
        if !has_custom_thumb {
            zip.start_file("thumbnail.png", opts)?;
            zip.write_all(&generate_fallback_thumbnail_png())?;
        }

        for (asset_path, asset_bytes) in extra_assets {
            zip.start_file(*asset_path, opts)?;
            zip.write_all(asset_bytes)?;
        }
        zip.finish()?;
    }

    Ok(cursor.into_inner())
}

fn color(r: f64, g: f64, b: f64, a: f64) -> Value {
    json!({ "r": r, "g": g, "b": b, "a": a })
}

fn solid(r: f64, g: f64, b: f64, a: f64, var: Option<&str>) -> Value {
    let mut p = json!({
        "type": "SOLID",
        "color": color(r, g, b, a),
        "opacity": 1.0,
        "visible": true
    });
    if let Some(v) = var {
        p["boundVariable"] = Value::String(v.into());
    }
    p
}

fn matrix(x: f64, y: f64) -> Value {
    json!({ "m00": 1.0, "m01": 0.0, "m02": x, "m10": 0.0, "m11": 1.0, "m12": y })
}

/// Generate a realistic Design System `.fig` file (`AcmeDesignSystem.fig`).
pub fn generate_sample_design_system_fig() -> AppResult<Vec<u8>> {
    let nodes = json!([
        { "guid": { "sessionID": 1, "localID": 0 }, "type": "DOCUMENT", "name": "Acme Design System", "visible": true },
        { "guid": { "sessionID": 1, "localID": 1 }, "parentIndex": { "guid": { "sessionID": 1, "localID": 0 }, "position": "!" }, "type": "CANVAS", "name": "Foundations & Components", "visible": true },

        // Variable Set: Semantic Tokens
        { "guid": { "sessionID": 1, "localID": 100 }, "type": "VARIABLE_SET", "name": "Acme Semantic Tokens" },
        { "guid": { "sessionID": 1, "localID": 101 }, "type": "VARIABLE", "name": "color/brand/primary", "variableSetID": { "sessionID": 1, "localID": 100 }, "variableResolvedType": "COLOR", "variableData": { "value": { "colorValue": color(0.388, 0.400, 0.945, 1.0) } } },
        { "guid": { "sessionID": 1, "localID": 102 }, "type": "VARIABLE", "name": "color/surface/canvas", "variableSetID": { "sessionID": 1, "localID": 100 }, "variableResolvedType": "COLOR", "variableData": { "value": { "colorValue": color(0.059, 0.067, 0.094, 1.0) } } },
        { "guid": { "sessionID": 1, "localID": 103 }, "type": "VARIABLE", "name": "color/surface/card", "variableSetID": { "sessionID": 1, "localID": 100 }, "variableResolvedType": "COLOR", "variableData": { "value": { "colorValue": color(0.098, 0.110, 0.153, 1.0) } } },
        { "guid": { "sessionID": 1, "localID": 104 }, "type": "VARIABLE", "name": "color/text/primary", "variableSetID": { "sessionID": 1, "localID": 100 }, "variableResolvedType": "COLOR", "variableData": { "value": { "colorValue": color(0.953, 0.961, 0.980, 1.0) } } },
        { "guid": { "sessionID": 1, "localID": 105 }, "type": "VARIABLE", "name": "color/text/muted", "variableSetID": { "sessionID": 1, "localID": 100 }, "variableResolvedType": "COLOR", "variableData": { "value": { "colorValue": color(0.580, 0.639, 0.722, 1.0) } } },
        { "guid": { "sessionID": 1, "localID": 106 }, "type": "VARIABLE", "name": "color/status/success", "variableSetID": { "sessionID": 1, "localID": 100 }, "variableResolvedType": "COLOR", "variableData": { "value": { "colorValue": color(0.133, 0.773, 0.369, 1.0) } } },
        { "guid": { "sessionID": 1, "localID": 107 }, "type": "VARIABLE", "name": "spacing/md", "variableSetID": { "sessionID": 1, "localID": 100 }, "variableResolvedType": "FLOAT", "variableData": { "value": { "floatValue": 16.0 } } },
        { "guid": { "sessionID": 1, "localID": 108 }, "type": "VARIABLE", "name": "radius/lg", "variableSetID": { "sessionID": 1, "localID": 100 }, "variableResolvedType": "FLOAT", "variableData": { "value": { "floatValue": 12.0 } } },

        // Master Component: Button/Primary
        {
            "guid": { "sessionID": 1, "localID": 200 },
            "parentIndex": { "guid": { "sessionID": 1, "localID": 1 }, "position": "!" },
            "type": "SYMBOL",
            "name": "Button/Primary",
            "componentKey": "acme-ds:button-primary",
            "description": "Primary CTA button with solid brand fill and focus ring",
            "visible": true, "opacity": 1.0,
            "size": { "x": 168.0, "y": 42.0 },
            "transform": matrix(40.0, 40.0),
            "cornerRadius": 10.0,
            "fillPaints": [solid(0.388, 0.400, 0.945, 1.0, Some("color/brand/primary"))],
            "stackMode": "HORIZONTAL", "stackSpacing": 8.0,
            "stackHorizontalPadding": 20.0, "stackVerticalPadding": 10.0,
            "stackPrimaryAlignItems": "CENTER", "stackCounterAlignItems": "CENTER"
        },
        {
            "guid": { "sessionID": 1, "localID": 201 },
            "parentIndex": { "guid": { "sessionID": 1, "localID": 200 }, "position": "!" },
            "type": "TEXT", "name": "Label", "visible": true, "opacity": 1.0,
            "size": { "x": 120.0, "y": 20.0 }, "transform": matrix(24.0, 11.0),
            "fillPaints": [solid(1.0, 1.0, 1.0, 1.0, Some("color/text/primary"))],
            "textData": { "characters": "Continue" },
            "fontName": { "family": "Inter", "style": "SemiBold" },
            "fontSize": 14.0, "lineHeight": { "value": 20.0 }, "textAlignHorizontal": "CENTER"
        },

        // Master Component: Button/Secondary
        {
            "guid": { "sessionID": 1, "localID": 210 },
            "parentIndex": { "guid": { "sessionID": 1, "localID": 1 }, "position": "\"" },
            "type": "SYMBOL",
            "name": "Button/Secondary",
            "componentKey": "acme-ds:button-secondary",
            "description": "Outline secondary action button",
            "visible": true, "opacity": 1.0,
            "size": { "x": 144.0, "y": 42.0 },
            "transform": matrix(240.0, 40.0),
            "cornerRadius": 10.0,
            "fillPaints": [solid(0.118, 0.133, 0.184, 1.0, Some("color/surface/card"))],
            "strokePaints": [solid(0.240, 0.270, 0.360, 1.0, None)],
            "strokeWeight": 1.0,
            "stackMode": "HORIZONTAL", "stackSpacing": 8.0,
            "stackHorizontalPadding": 16.0, "stackVerticalPadding": 10.0,
            "stackPrimaryAlignItems": "CENTER", "stackCounterAlignItems": "CENTER"
        },

        // Master Component: Badge/Status
        {
            "guid": { "sessionID": 1, "localID": 220 },
            "parentIndex": { "guid": { "sessionID": 1, "localID": 1 }, "position": "#" },
            "type": "SYMBOL",
            "name": "Badge/Status",
            "componentKey": "acme-ds:badge-status",
            "description": "Semantic status pill badge (success, warning, neutral)",
            "visible": true, "opacity": 1.0,
            "size": { "x": 96.0, "y": 26.0 },
            "transform": matrix(420.0, 48.0),
            "cornerRadius": 999.0,
            "fillPaints": [solid(0.133, 0.773, 0.369, 0.16, Some("color/status/success"))],
            "stackMode": "HORIZONTAL", "stackSpacing": 6.0,
            "stackHorizontalPadding": 10.0, "stackVerticalPadding": 4.0,
            "stackPrimaryAlignItems": "CENTER", "stackCounterAlignItems": "CENTER"
        },

        // Master Component: Input/TextField
        {
            "guid": { "sessionID": 1, "localID": 230 },
            "parentIndex": { "guid": { "sessionID": 1, "localID": 1 }, "position": "$" },
            "type": "SYMBOL",
            "name": "Input/TextField",
            "componentKey": "acme-ds:input-textfield",
            "description": "Accessible labeled form input with helper and error state",
            "visible": true, "opacity": 1.0,
            "size": { "x": 320.0, "y": 44.0 },
            "transform": matrix(40.0, 120.0),
            "cornerRadius": 8.0,
            "fillPaints": [solid(0.075, 0.086, 0.122, 1.0, Some("color/surface/canvas"))],
            "strokePaints": [solid(0.220, 0.255, 0.345, 1.0, None)],
            "strokeWeight": 1.0,
            "stackMode": "HORIZONTAL", "stackSpacing": 8.0,
            "stackHorizontalPadding": 12.0, "stackVerticalPadding": 10.0,
            "stackPrimaryAlignItems": "MIN", "stackCounterAlignItems": "CENTER"
        },

        // Master Component: Card/Metric
        {
            "guid": { "sessionID": 1, "localID": 240 },
            "parentIndex": { "guid": { "sessionID": 1, "localID": 1 }, "position": "%" },
            "type": "SYMBOL",
            "name": "Card/Metric",
            "componentKey": "acme-ds:card-metric",
            "description": "KPI summary card with label, value, and delta trend",
            "visible": true, "opacity": 1.0,
            "size": { "x": 260.0, "y": 116.0 },
            "transform": matrix(40.0, 200.0),
            "cornerRadius": 12.0,
            "fillPaints": [solid(0.098, 0.110, 0.153, 1.0, Some("color/surface/card"))],
            "strokePaints": [solid(0.184, 0.212, 0.286, 1.0, None)],
            "strokeWeight": 1.0,
            "stackMode": "VERTICAL", "stackSpacing": 8.0,
            "stackHorizontalPadding": 20.0, "stackVerticalPadding": 18.0,
            "stackPrimaryAlignItems": "MIN", "stackCounterAlignItems": "MIN"
        }
    ]);

    package_fig_zip("AcmeDesignSystem.fig", nodes)
}

/// Generate a realistic Product Screen `.fig` file (`CheckoutDashboard.fig`) that references
/// components from `AcmeDesignSystem.fig` via external `componentKey`s.
pub fn generate_sample_screen_fig() -> AppResult<Vec<u8>> {
    let nodes = json!([
        { "guid": { "sessionID": 2, "localID": 0 }, "type": "DOCUMENT", "name": "Checkout & Billing Flows", "visible": true },
        { "guid": { "sessionID": 2, "localID": 1 }, "parentIndex": { "guid": { "sessionID": 2, "localID": 0 }, "position": "!" }, "type": "CANVAS", "name": "Billing Screen", "visible": true },

        // Main Screen Frame: BillingOverview
        {
            "guid": { "sessionID": 2, "localID": 10 },
            "parentIndex": { "guid": { "sessionID": 2, "localID": 1 }, "position": "!" },
            "type": "FRAME",
            "name": "BillingOverview",
            "visible": true, "opacity": 1.0,
            "size": { "x": 960.0, "y": 640.0 },
            "transform": matrix(0.0, 0.0),
            "cornerRadius": 16.0,
            "fillPaints": [solid(0.059, 0.067, 0.094, 1.0, Some("color/surface/canvas"))],
            "strokePaints": [solid(0.165, 0.192, 0.263, 1.0, None)],
            "strokeWeight": 1.0,
            "stackMode": "VERTICAL", "stackSpacing": 24.0,
            "stackHorizontalPadding": 32.0, "stackVerticalPadding": 28.0,
            "stackPrimaryAlignItems": "MIN", "stackCounterAlignItems": "MIN"
        },

        // Header Row
        {
            "guid": { "sessionID": 2, "localID": 11 },
            "parentIndex": { "guid": { "sessionID": 2, "localID": 10 }, "position": "!" },
            "type": "FRAME", "name": "HeaderBar",
            "visible": true, "opacity": 1.0,
            "size": { "x": 896.0, "y": 56.0 },
            "transform": matrix(32.0, 28.0),
            "stackMode": "HORIZONTAL", "stackSpacing": 16.0,
            "stackHorizontalPadding": 0.0, "stackVerticalPadding": 0.0,
            "stackPrimaryAlignItems": "SPACE_BETWEEN", "stackCounterAlignItems": "CENTER"
        },
        {
            "guid": { "sessionID": 2, "localID": 12 },
            "parentIndex": { "guid": { "sessionID": 2, "localID": 11 }, "position": "!" },
            "type": "FRAME", "name": "TitleGroup",
            "visible": true, "opacity": 1.0,
            "size": { "x": 420.0, "y": 52.0 },
            "transform": matrix(0.0, 2.0),
            "stackMode": "VERTICAL", "stackSpacing": 4.0,
            "stackHorizontalPadding": 0.0, "stackVerticalPadding": 0.0,
            "stackPrimaryAlignItems": "MIN", "stackCounterAlignItems": "MIN"
        },
        {
            "guid": { "sessionID": 2, "localID": 13 },
            "parentIndex": { "guid": { "sessionID": 2, "localID": 12 }, "position": "!" },
            "type": "TEXT", "name": "PageTitle",
            "visible": true, "opacity": 1.0,
            "size": { "x": 360.0, "y": 30.0 },
            "transform": matrix(0.0, 0.0),
            "fillPaints": [solid(0.953, 0.961, 0.980, 1.0, Some("color/text/primary"))],
            "textData": { "characters": "Enterprise Billing & Usage" },
            "fontName": { "family": "Inter", "style": "Bold" },
            "fontSize": 22.0, "lineHeight": { "value": 30.0 }, "textAlignHorizontal": "LEFT"
        },
        {
            "guid": { "sessionID": 2, "localID": 14 },
            "parentIndex": { "guid": { "sessionID": 2, "localID": 12 }, "position": "\"" },
            "type": "TEXT", "name": "PageSubtitle",
            "visible": true, "opacity": 1.0,
            "size": { "x": 420.0, "y": 18.0 },
            "transform": matrix(0.0, 34.0),
            "fillPaints": [solid(0.580, 0.639, 0.722, 1.0, Some("color/text/muted"))],
            "textData": { "characters": "Manage seats, invoices, and real-time ACP agent compute quota." },
            "fontName": { "family": "Inter", "style": "Regular" },
            "fontSize": 13.0, "lineHeight": { "value": 18.0 }, "textAlignHorizontal": "LEFT"
        },

        // Header Actions
        {
            "guid": { "sessionID": 2, "localID": 15 },
            "parentIndex": { "guid": { "sessionID": 2, "localID": 11 }, "position": "\"" },
            "type": "FRAME", "name": "HeaderActions",
            "visible": true, "opacity": 1.0,
            "size": { "x": 388.0, "y": 42.0 },
            "transform": matrix(508.0, 7.0),
            "stackMode": "HORIZONTAL", "stackSpacing": 12.0,
            "stackHorizontalPadding": 0.0, "stackVerticalPadding": 0.0,
            "stackPrimaryAlignItems": "MAX", "stackCounterAlignItems": "CENTER"
        },
        {
            "guid": { "sessionID": 2, "localID": 16 },
            "parentIndex": { "guid": { "sessionID": 2, "localID": 15 }, "position": "!" },
            "type": "INSTANCE", "name": "Badge/Status",
            "componentKey": "acme-ds:badge-status",
            "symbolData": {
                "symbolID": { "sessionID": 99, "localID": 220 },
                "componentKey": "acme-ds:badge-status",
                "symbolOverrides": [{ "name": "label", "textData": { "characters": "Pro Active" } }]
            },
            "visible": true, "opacity": 1.0,
            "size": { "x": 96.0, "y": 28.0 }, "transform": matrix(0.0, 7.0),
            "cornerRadius": 999.0,
            "fillPaints": [solid(0.133, 0.773, 0.369, 0.16, Some("color/status/success"))]
        },
        {
            "guid": { "sessionID": 2, "localID": 17 },
            "parentIndex": { "guid": { "sessionID": 2, "localID": 15 }, "position": "\"" },
            "type": "INSTANCE", "name": "Button/Secondary",
            "componentKey": "acme-ds:button-secondary",
            "symbolData": {
                "symbolID": { "sessionID": 99, "localID": 210 },
                "componentKey": "acme-ds:button-secondary",
                "symbolOverrides": [{ "name": "label", "textData": { "characters": "Export PDF" } }]
            },
            "visible": true, "opacity": 1.0,
            "size": { "x": 120.0, "y": 40.0 }, "transform": matrix(108.0, 1.0),
            "cornerRadius": 10.0,
            "fillPaints": [solid(0.118, 0.133, 0.184, 1.0, Some("color/surface/card"))],
            "strokePaints": [solid(0.240, 0.270, 0.360, 1.0, None)],
            "strokeWeight": 1.0
        },
        {
            "guid": { "sessionID": 2, "localID": 18 },
            "parentIndex": { "guid": { "sessionID": 2, "localID": 15 }, "position": "#" },
            "type": "INSTANCE", "name": "Button/Primary",
            "componentKey": "acme-ds:button-primary",
            "symbolData": {
                "symbolID": { "sessionID": 99, "localID": 200 },
                "componentKey": "acme-ds:button-primary",
                "symbolOverrides": [{ "name": "label", "textData": { "characters": "Upgrade Plan" } }]
            },
            "visible": true, "opacity": 1.0,
            "size": { "x": 148.0, "y": 40.0 }, "transform": matrix(240.0, 1.0),
            "cornerRadius": 10.0,
            "fillPaints": [solid(0.388, 0.400, 0.945, 1.0, Some("color/brand/primary"))]
        },

        // KPI Metrics Row (3x Card/Metric instances)
        {
            "guid": { "sessionID": 2, "localID": 20 },
            "parentIndex": { "guid": { "sessionID": 2, "localID": 10 }, "position": "\"" },
            "type": "FRAME", "name": "MetricsGrid",
            "visible": true, "opacity": 1.0,
            "size": { "x": 896.0, "y": 118.0 },
            "transform": matrix(32.0, 108.0),
            "stackMode": "HORIZONTAL", "stackSpacing": 16.0,
            "stackHorizontalPadding": 0.0, "stackVerticalPadding": 0.0,
            "stackPrimaryAlignItems": "MIN", "stackCounterAlignItems": "MIN"
        },
        {
            "guid": { "sessionID": 2, "localID": 21 },
            "parentIndex": { "guid": { "sessionID": 2, "localID": 20 }, "position": "!" },
            "type": "INSTANCE", "name": "Card/Metric",
            "componentKey": "acme-ds:card-metric",
            "symbolData": {
                "symbolID": { "sessionID": 99, "localID": 240 },
                "componentKey": "acme-ds:card-metric",
                "symbolOverrides": [
                    { "name": "title", "textData": { "characters": "Monthly Spend" } },
                    { "name": "value", "textData": { "characters": "$2,480" } }
                ]
            },
            "visible": true, "opacity": 1.0,
            "size": { "x": 288.0, "y": 116.0 }, "transform": matrix(0.0, 0.0),
            "cornerRadius": 12.0,
            "fillPaints": [solid(0.098, 0.110, 0.153, 1.0, Some("color/surface/card"))],
            "strokePaints": [solid(0.184, 0.212, 0.286, 1.0, None)],
            "strokeWeight": 1.0
        },
        {
            "guid": { "sessionID": 2, "localID": 22 },
            "parentIndex": { "guid": { "sessionID": 2, "localID": 20 }, "position": "\"" },
            "type": "INSTANCE", "name": "Card/Metric",
            "componentKey": "acme-ds:card-metric",
            "symbolData": {
                "symbolID": { "sessionID": 99, "localID": 240 },
                "componentKey": "acme-ds:card-metric",
                "symbolOverrides": [
                    { "name": "title", "textData": { "characters": "Active Seats" } },
                    { "name": "value", "textData": { "characters": "18 / 25" } }
                ]
            },
            "visible": true, "opacity": 1.0,
            "size": { "x": 288.0, "y": 116.0 }, "transform": matrix(304.0, 0.0),
            "cornerRadius": 12.0,
            "fillPaints": [solid(0.098, 0.110, 0.153, 1.0, Some("color/surface/card"))],
            "strokePaints": [solid(0.184, 0.212, 0.286, 1.0, None)],
            "strokeWeight": 1.0
        },
        {
            "guid": { "sessionID": 2, "localID": 23 },
            "parentIndex": { "guid": { "sessionID": 2, "localID": 20 }, "position": "#" },
            "type": "INSTANCE", "name": "Card/Metric",
            "componentKey": "acme-ds:card-metric",
            "symbolData": {
                "symbolID": { "sessionID": 99, "localID": 240 },
                "componentKey": "acme-ds:card-metric",
                "symbolOverrides": [
                    { "name": "title", "textData": { "characters": "ACP Agent Runs" } },
                    { "name": "value", "textData": { "characters": "1,420" } }
                ]
            },
            "visible": true, "opacity": 1.0,
            "size": { "x": 288.0, "y": 116.0 }, "transform": matrix(608.0, 0.0),
            "cornerRadius": 12.0,
            "fillPaints": [solid(0.098, 0.110, 0.153, 1.0, Some("color/surface/card"))],
            "strokePaints": [solid(0.184, 0.212, 0.286, 1.0, None)],
            "strokeWeight": 1.0
        },

        // Payment Form Panel
        {
            "guid": { "sessionID": 2, "localID": 30 },
            "parentIndex": { "guid": { "sessionID": 2, "localID": 10 }, "position": "#" },
            "type": "FRAME", "name": "PaymentSettingsCard",
            "visible": true, "opacity": 1.0,
            "size": { "x": 896.0, "y": 248.0 },
            "transform": matrix(32.0, 250.0),
            "cornerRadius": 12.0,
            "fillPaints": [solid(0.098, 0.110, 0.153, 1.0, Some("color/surface/card"))],
            "strokePaints": [solid(0.184, 0.212, 0.286, 1.0, None)],
            "strokeWeight": 1.0,
            "stackMode": "VERTICAL", "stackSpacing": 16.0,
            "stackHorizontalPadding": 24.0, "stackVerticalPadding": 24.0,
            "stackPrimaryAlignItems": "MIN", "stackCounterAlignItems": "MIN"
        },
        {
            "guid": { "sessionID": 2, "localID": 31 },
            "parentIndex": { "guid": { "sessionID": 2, "localID": 30 }, "position": "!" },
            "type": "TEXT", "name": "SectionTitle",
            "visible": true, "opacity": 1.0,
            "size": { "x": 320.0, "y": 24.0 },
            "transform": matrix(24.0, 24.0),
            "fillPaints": [solid(0.953, 0.961, 0.980, 1.0, Some("color/text/primary"))],
            "textData": { "characters": "Billing Contact & Tax ID" },
            "fontName": { "family": "Inter", "style": "SemiBold" },
            "fontSize": 16.0, "lineHeight": { "value": 24.0 }, "textAlignHorizontal": "LEFT"
        },
        {
            "guid": { "sessionID": 2, "localID": 32 },
            "parentIndex": { "guid": { "sessionID": 2, "localID": 30 }, "position": "\"" },
            "type": "FRAME", "name": "FormFieldsRow",
            "visible": true, "opacity": 1.0,
            "size": { "x": 848.0, "y": 48.0 },
            "transform": matrix(24.0, 64.0),
            "stackMode": "HORIZONTAL", "stackSpacing": 16.0,
            "stackHorizontalPadding": 0.0, "stackVerticalPadding": 0.0,
            "stackPrimaryAlignItems": "MIN", "stackCounterAlignItems": "CENTER"
        },
        {
            "guid": { "sessionID": 2, "localID": 33 },
            "parentIndex": { "guid": { "sessionID": 2, "localID": 32 }, "position": "!" },
            "type": "INSTANCE", "name": "Input/TextField",
            "componentKey": "acme-ds:input-textfield",
            "symbolData": {
                "symbolID": { "sessionID": 99, "localID": 230 },
                "componentKey": "acme-ds:input-textfield",
                "symbolOverrides": [{ "name": "placeholder", "textData": { "characters": "billing@acme.dev" } }]
            },
            "visible": true, "opacity": 1.0,
            "size": { "x": 416.0, "y": 44.0 }, "transform": matrix(0.0, 2.0),
            "cornerRadius": 8.0,
            "fillPaints": [solid(0.075, 0.086, 0.122, 1.0, Some("color/surface/canvas"))],
            "strokePaints": [solid(0.220, 0.255, 0.345, 1.0, None)],
            "strokeWeight": 1.0
        },
        {
            "guid": { "sessionID": 2, "localID": 34 },
            "parentIndex": { "guid": { "sessionID": 2, "localID": 32 }, "position": "\"" },
            "type": "INSTANCE", "name": "Input/TextField",
            "componentKey": "acme-ds:input-textfield",
            "symbolData": {
                "symbolID": { "sessionID": 99, "localID": 230 },
                "componentKey": "acme-ds:input-textfield",
                "symbolOverrides": [{ "name": "placeholder", "textData": { "characters": "VAT / CNPJ" } }]
            },
            "visible": true, "opacity": 1.0,
            "size": { "x": 416.0, "y": 44.0 }, "transform": matrix(432.0, 2.0),
            "cornerRadius": 8.0,
            "fillPaints": [solid(0.075, 0.086, 0.122, 1.0, Some("color/surface/canvas"))],
            "strokePaints": [solid(0.220, 0.255, 0.345, 1.0, None)],
            "strokeWeight": 1.0
        },

        // Intentionally unmapped component + hardcoded color to demonstrate DS Audit & Token Drift!
        {
            "guid": { "sessionID": 2, "localID": 40 },
            "parentIndex": { "guid": { "sessionID": 2, "localID": 10 }, "position": "$" },
            "type": "INSTANCE", "name": "PromoBanner/AnnualDiscount",
            "componentKey": "external:unmapped-promo-banner",
            "symbolData": {
                "symbolID": { "sessionID": 77, "localID": 1 },
                "componentKey": "external:unmapped-promo-banner"
            },
            "visible": true, "opacity": 1.0,
            "size": { "x": 896.0, "y": 72.0 },
            "transform": matrix(32.0, 522.0),
            "cornerRadius": 12.0,
            "fillPaints": [solid(0.976, 0.451, 0.086, 0.18, None)],
            "strokePaints": [solid(0.976, 0.451, 0.086, 0.65, None)],
            "strokeWeight": 1.0,
            "stackMode": "HORIZONTAL", "stackSpacing": 12.0,
            "stackHorizontalPadding": 20.0, "stackVerticalPadding": 16.0,
            "stackPrimaryAlignItems": "SPACE_BETWEEN", "stackCounterAlignItems": "CENTER"
        },
        {
            "guid": { "sessionID": 2, "localID": 41 },
            "parentIndex": { "guid": { "sessionID": 2, "localID": 40 }, "position": "!" },
            "type": "TEXT", "name": "PromoCopy",
            "visible": true, "opacity": 1.0,
            "size": { "x": 580.0, "y": 20.0 },
            "transform": matrix(20.0, 26.0),
            "fillPaints": [solid(0.992, 0.729, 0.455, 1.0, None)],
            "textData": { "characters": "Save 20% by switching your workspace to annual enterprise billing." },
            "fontName": { "family": "Inter", "style": "Medium" },
            "fontSize": 14.0, "lineHeight": { "value": 20.0 }, "textAlignHorizontal": "LEFT"
        }
    ]);

    package_fig_zip("CheckoutDashboard.fig", nodes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::figma::parser::{parse_fig_bytes, resolve_cross_file_references, DocumentRole};

    #[test]
    fn test_sample_fig_generation_and_cross_file_resolution() {
        let ds_bytes = generate_sample_design_system_fig().unwrap();
        let screen_bytes = generate_sample_screen_fig().unwrap();

        let ds_doc = parse_fig_bytes(
            &ds_bytes,
            None,
            "AcmeDesignSystem.fig".into(),
            DocumentRole::DesignSystem,
        )
        .unwrap();
        let screen_doc = parse_fig_bytes(
            &screen_bytes,
            None,
            "CheckoutDashboard.fig".into(),
            DocumentRole::Screen,
        )
        .unwrap();

        assert_eq!(ds_doc.components.len(), 5);
        assert_eq!(ds_doc.variables.len(), 8);
        assert_eq!(screen_doc.pages.len(), 1);

        let mut docs = vec![ds_doc, screen_doc];
        resolve_cross_file_references(&mut docs);

        // Verify Button/Primary instance inside BillingOverview resolved against AcmeDesignSystem.fig!
        let billing_frame = &docs[1].pages[0].children[0];
        let header_actions = &billing_frame.children[0].children[1];
        let primary_btn = &header_actions.children[2];
        let inst = primary_btn.instance_ref.as_ref().unwrap();
        assert_eq!(inst.resolution, "cross_file_ds");
        assert_eq!(inst.component_name.as_deref(), Some("Button/Primary"));

        // Verify PromoBanner remained unresolved_external
        let promo = &billing_frame.children[3];
        assert_eq!(
            promo.instance_ref.as_ref().unwrap().resolution,
            "unresolved_external"
        );
    }
}
