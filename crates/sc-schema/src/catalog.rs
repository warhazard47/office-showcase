use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub const CATALOG_VERSION_2026_11: &str = "2026.11";

/// Platform-owned connector catalog. Users only reference connector IDs from here.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    pub schema: String,
    pub version: String,
    pub connectors: Vec<ConnectorTypeDef>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ConnectorTypeDef {
    pub id: String,
    pub label: String,
    pub mates_with: String,
    pub signals: Vec<String>,
}

impl Catalog {
    pub fn find_connector(&self, id: &str) -> Option<&ConnectorTypeDef> {
        self.connectors.iter().find(|c| c.id == id)
    }
}

/// Built-in v1.1 platform connector catalog (Section 2.1).
pub fn default_catalog_2026_11() -> Catalog {
    Catalog {
        schema: "sc.catalog/1".to_string(),
        version: CATALOG_VERSION_2026_11.to_string(),
        connectors: vec![
            ConnectorTypeDef {
                id: "usb_c".to_string(),
                label: "USB Type-C (Data + PD Power)".to_string(),
                mates_with: "usb_c".to_string(),
                signals: vec!["usb".to_string(), "power:dc".to_string()],
            },
            ConnectorTypeDef {
                id: "usb_a".to_string(),
                label: "USB Type-A / 3.0".to_string(),
                mates_with: "usb_a".to_string(),
                signals: vec!["usb".to_string()],
            },
            ConnectorTypeDef {
                id: "rj45".to_string(),
                label: "Ethernet RJ45".to_string(),
                mates_with: "rj45".to_string(),
                signals: vec!["network".to_string()],
            },
            ConnectorTypeDef {
                id: "ac_tactical".to_string(),
                label: "Power AC Tactical (Mil-Spec)".to_string(),
                mates_with: "ac_tactical".to_string(),
                signals: vec!["power:ac".to_string()],
            },
            ConnectorTypeDef {
                id: "ac_cf".to_string(),
                label: "Power AC Type C/F (Indonesia 2-Pin)".to_string(),
                mates_with: "ac_cf".to_string(),
                signals: vec!["power:ac".to_string()],
            },
            ConnectorTypeDef {
                id: "ac_cee".to_string(),
                label: "Power AC CEE 16A Blue (Industrial)".to_string(),
                mates_with: "ac_cee".to_string(),
                signals: vec!["power:ac".to_string()],
            },
            ConnectorTypeDef {
                id: "ac_iec".to_string(),
                label: "Power AC IEC C13 (PC / Monitor)".to_string(),
                mates_with: "ac_iec".to_string(),
                signals: vec!["power:ac".to_string()],
            },
            ConnectorTypeDef {
                id: "ac_iec_c8".to_string(),
                label: "Power AC Figure-8 C7/C8 (Laptop / Charger)".to_string(),
                mates_with: "ac_iec_c8".to_string(),
                signals: vec!["power:ac".to_string()],
            },
            ConnectorTypeDef {
                id: "hdmi".to_string(),
                label: "HDMI".to_string(),
                mates_with: "hdmi".to_string(),
                signals: vec!["video".to_string(), "audio".to_string()],
            },
            ConnectorTypeDef {
                id: "displayport".to_string(),
                label: "DisplayPort (DP)".to_string(),
                mates_with: "displayport".to_string(),
                signals: vec!["video".to_string(), "audio".to_string()],
            },
            ConnectorTypeDef {
                id: "vga".to_string(),
                label: "VGA (D-Sub Monitor)".to_string(),
                mates_with: "vga".to_string(),
                signals: vec!["video".to_string()],
            },
            ConnectorTypeDef {
                id: "audio_35mm".to_string(),
                label: "Audio Jack 3.5mm".to_string(),
                mates_with: "audio_35mm".to_string(),
                signals: vec!["audio".to_string()],
            },
            ConnectorTypeDef {
                id: "sd_card".to_string(),
                label: "SD Card Reader".to_string(),
                mates_with: "sd_card".to_string(),
                signals: vec!["storage".to_string()],
            },
            ConnectorTypeDef {
                id: "dc_barrel".to_string(),
                label: "DC Barrel Power".to_string(),
                mates_with: "dc_barrel".to_string(),
                signals: vec!["power:dc".to_string()],
            },
        ],
    }
}
