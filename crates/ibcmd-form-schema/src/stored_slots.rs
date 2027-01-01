//! Layout and property envelope checks independent of XML omission rules.
use crate::{FormControlFramingSchema as Frame, FormControlKind, FormRootVariant};

/// Identify a complete native record before interpreting any of its codes.
/// The optional functional-rights tuple precedes the discriminator. A
/// conditional prefix is removed before looking up the measured coordinates.
pub struct StoredLayout {
    pub prefix: Option<usize>,
    pub options: Option<usize>,
}

impl StoredLayout {
    pub fn from_fields(fields: &[&str]) -> Option<Self> {
        let wrapper = *fields.first()?;
        let conditional = if wrapper == "31" { 4 } else { 5 };
        let prefix = (*fields.get(conditional - 1)? == "1"
            && fields.get(conditional)?.starts_with('{'))
        .then_some(conditional);
        let len = fields.len() - usize::from(prefix.is_some());
        let options = match (wrapper, len) {
            ("37", 59 | 60) => Some(crate::FormFieldSchema::OPTIONS_BASE_SLOT),
            ("22", 29..) => Some(crate::FormNestedAutoCommandBarSchema::MARKER_SLOT),
            ("12", 36) => Some(crate::FormExtendedTooltipSchema::OPTIONS_SLOT),
            ("5", 24..) => Some(crate::FormSearchStringAdditionSchema::OPTIONS_SLOT),
            ("55", 99..) | ("31", 52) => None,
            _ => return None,
        };
        let identity = fields.get(Frame::IDENTITY_SLOT)?;
        let native = identity
            .strip_prefix('{')?
            .strip_suffix('}')?
            .split_once(',')
            .is_some_and(|(_, class)| {
                class
                    .trim()
                    .eq_ignore_ascii_case(ibcmd_format_schema::form::FORM_ITEM_CLASS_UUID)
            });
        // Implicit column menus use the same layout with a null identity.
        let anonymous_menu = wrapper == "22"
            && fields.get(conditional + usize::from(prefix.is_some())) == Some(&"8")
            && *identity == "{0}";
        (native || anonymous_menu).then_some(Self { prefix, options })
    }

    /// Check marker and arity separately so a bad service code reports the
    /// member it occupies. Command bar revision one adds a trailing zero.
    pub fn options_error(kind: FormControlKind, options: &[&str]) -> Option<usize> {
        match kind {
            FormControlKind::AutoCommandBar => match options {
                ["0", _, _] | ["1", _, _, "0"] => None,
                ["1", _, _, _] => Some(3),
                _ => Some(0),
            },
            FormControlKind::ContextMenu if matches!(options, ["1", _]) => None,
            _ => (!Frame::options_are_known(kind, options)).then_some(0),
        }
    }

    pub fn inactive_multiple_values(values: &[&str]) -> bool {
        values == ["0"]
    }

    /// The XML codecs return no value for these unset tuples. A style
    /// reference can be checked structurally before its UUID is resolved.
    pub fn deferred_color(outer: &[&str]) -> bool {
        match outer {
            ["3", "4", payload] => payload
                .strip_prefix('{')
                .and_then(|s| s.strip_suffix('}'))
                .is_some_and(|value| value.trim() == "0"),
            ["3", "3", reference] => style_reference(reference),
            ["4", "0" | "1" | "2" | "3" | "4", payload, kind] => {
                kind.parse::<i64>().is_ok()
                    && (style_reference(payload)
                        || payload
                            .strip_prefix('{')
                            .and_then(|s| s.strip_suffix('}'))
                            .is_some_and(|value| value.trim().parse::<i64>().is_ok()))
            }
            _ => false,
        }
    }

    pub fn deferred_font(outer: &[&str]) -> bool {
        match outer {
            ["7" | "8", "3", "0", "1", "100"] => true,
            ["8", "0", .., "0"] => outer.len() == 20,
            ["7" | "8", "2", mask, reference, values @ .., "1", scale] => {
                style_reference(reference)
                    && mask
                        .parse::<u32>()
                        .is_ok_and(|mask| (mask & 0x3f).count_ones() as usize == values.len())
                    && scale.parse::<u32>().is_ok()
            }
            _ => false,
        }
    }
}

fn style_reference(reference: &str) -> bool {
    reference
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .and_then(|s| s.split_once(','))
        .is_some_and(|(zero, id)| {
            zero.trim() == "0" && uuid::Uuid::parse_str(id.trim()).is_ok_and(|id| !id.is_nil())
        })
}

pub fn nil_folder_usage(name: &str, fields: &[&str]) -> bool {
    matches!(name, "UseForFoldersAndItems" | "ChoiceFoldersAndItems")
        && FormRootVariant::from_fields(fields) == Some(FormRootVariant::Nil)
}

/// Form and table keys may both carry enum values. The UUID is part of
/// the type, so a number under a foreign enum is not a measured code.
pub fn entry_code<'a>(name: &str, fields: &[&'a str]) -> Option<&'a str> {
    use ibcmd_format_schema::form_commands::*;
    let expected = match name {
        "AutoTime" => FORM_AUTO_TIME_UUID,
        "UsePostingMode" => FORM_USE_POSTING_MODE_UUID,
        "AutoShowState" => FORM_AUTO_SHOW_STATE_UUID,
        "ReportFormType" => FORM_REPORT_FORM_TYPE_UUID,
        "ReportResultViewMode" => FORM_REPORT_RESULT_VIEW_MODE_UUID,
        "ViewModeApplicationOnSetReportResult" => {
            FORM_VIEW_MODE_APPLICATION_ON_SET_REPORT_RESULT_UUID
        }
        "UseForFoldersAndItems" | "ChoiceFoldersAndItems" => FORM_USE_FOR_FOLDERS_AND_ITEMS_UUID,
        "UpdateOnDataChange" => FORM_UPDATE_ON_DATA_CHANGE_UUID,
        _ => {
            return match FormRootVariant::from_fields(fields)? {
                FormRootVariant::Boolean(code) if name != "AutoRefreshPeriod" => Some(code),
                FormRootVariant::Number(raw) if name == "AutoRefreshPeriod" => Some(raw),
                _ => None,
            };
        }
    };
    match FormRootVariant::from_fields(fields)? {
        FormRootVariant::Reference { type_uuid, payload }
            if type_uuid.eq_ignore_ascii_case(expected) =>
        {
            Some(payload)
        }
        _ => None,
    }
}
