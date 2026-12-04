//! Unified data-driven peripheral battery protocol table & frame decoders,
//! combining Octans, Wireless-Device-Battery-Monitor-CN, and GameSir G7 Pro telemetry.

use crate::frame::{
    CurveId, RawReading, beitong_kp20_dec, beitong_kp20_enc, crc_compx, crc_sum_range, crc_xor,
    crc16_ccitt_false, mv_to_percent, round_div,
};
use crate::hid::{HidHandle, HidInterfaceInfo, infer_kind_from_group};
use volt_model::{ConnectionKind, DeviceKind, PowerState};
use windows::Win32::System::Threading::Sleep;

#[inline(never)]
pub(crate) fn fmt_proto_id(label: &str, vid: u16, pid: u16) -> String {
    format!("{label} · {vid:04X}:{pid:04X}")
}

pub(crate) fn device_kind_name(k: DeviceKind) -> &'static str {
    match k {
        DeviceKind::Mouse => "Mouse",
        DeviceKind::Keyboard => "Keyboard",
        DeviceKind::Headset => "Headset",
        DeviceKind::Gamepad => "Gamepad",
        DeviceKind::Earbuds => "Earbuds",
        DeviceKind::Stylus => "Stylus",
        DeviceKind::Speaker => "Speaker",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProtoVariant {
    // Gamepads (GameSir G7 Pro + Cyclone 2 + Nova + Flydigi + Beitong + Console)
    GameSirG7ProStream,
    GameSirCyclone2,
    GameSirSuperNova,
    GameSirNova2Lite,
    FlydigiV1DInput,
    FlydigiV2Vendor,
    BeitongKp40,
    BeitongKp20Cipher,
    DualSense,
    DualShock4,
    SwitchPro,
    EightBitDo,
    Steam2025,
    NvidiaShield,
    AmazonLuna,
    SInput,
    // Razer
    Razer90Mouse,
    Razer90KbWireless,
    RazerBsV2_2020,
    RazerPaHeadset,
    // Sinowealth / DriverCore 65B (Glorious, WLmouse, G-Wolves, Lamzu, Arbiter Akitsu)
    Sinowealth65B,
    ArbiterAkitsu,
    // Compx 17B & Endgame 4K
    CompxOutput17B,
    CompxFeature17B,
    Endgame4KDongle,
    // ATK / VXE / VGN
    Atk54L15,
    Atk52840,
    AtkMouseInfo,
    AtkHoltek,
    AtkEvision,
    AtkHfdKb,
    VgnKing,
    VgnLdms,
    VgnZhou,
    VgnSirenV2,
    // ASUS ROG
    RogDirect1207,
    RogOmniMouse,
    RogOmniKb,
    RogKb1201,
    RogAvneraHs,
    // Corsair
    CorsairBragi,
    CorsairVoidElite,
    CorsairLegacyNxp,
    // SteelSeries
    SsRival3,
    SsAerox,
    SsApexPro,
    SsNova7,
    SsNova5,
    SsArctis7Plus,
    SsNovaPro,
    SsNovaElite,
    SsArctis1,
    SsArctis7,
    SsArctis9,
    SsGameBuds,
    // HyperX
    HxGen1,
    HxKingston,
    HxGen2,
    HxHaste2,
    HxCloud3S,
    HxAlpha2,
    HxAlphaWireless,
    HxFlight,
    HxAiroha,
    // Rapoo
    RapooMouseR7,
    RapooGen1Ba,
    RapooVisionAp,
    RapooKbBd,
    // MCHOSE
    MchoseHid4D,
    MchoseM7,
    MchoseG7,
    MchoseBy20B,
    MchoseQhwKb,
    MchoseV9Hs,
    // ZOWIE / VAXEE / Finalmouse / Ninjutso / Sprime
    ZowieEcCw,
    ZowieDwSplit,
    VaxeeF0E,
    FinalmouseUlx,
    NinjutsoV2Sprime,
    NinjutsoV3,
    // Keyboards & Domestic Mice / Headsets
    KeychronMouse1K,
    KeychronMouse4K8K,
    KeychronKb,
    ViaRawHid,
    SemicoAa55,
    CherryMx30S,
    RongyuanF7,
    WobRainy75V2,
    PmoWave75,
    Durgod82,
    DareuTgKb,
    AulaSc580,
    AulaKbdAa,
    Langtu20,
    DeluxM618,
    DeluxM800,
    Eweadn30,
    EweadnYdx,
    BycomboG5Ms,
    ValkyriePar,
    MachenikeIton,
    Incott09,
    BekenPush,
    ChaosM2,
    MsiVersa,
    CmMm712,
    NzxtLift,
    AlienwareKb,
    AlienwareAw920H,
    FractalScape,
    SonyInzoneHci,
    SonyPulse3D,
    AudezeMaxwell,
    JblFeature,
    MoondropGm01,
    IkfLinkCodec,
    JieliRcsp,
    PolyBt600,
}

#[derive(Debug, Clone, Copy)]
pub struct ProtoEntry {
    pub brand: &'static str,
    pub name: &'static str,
    pub vid: u16,
    pub pid: u16,        // 0xFFFF = wildcard PID
    pub usage_page: u16, // 0 = any
    pub usage: u16,      // 0 = any
    pub iface_num: i8,   // -1 = any
    pub kind: DeviceKind,
    pub conn: ConnectionKind,
    pub variant: ProtoVariant,
}

const fn p(
    brand: &'static str,
    name: &'static str,
    vid: u16,
    pid: u16,
    usage_page: u16,
    usage: u16,
    iface_num: i8,
    kind: DeviceKind,
    conn: ConnectionKind,
    variant: ProtoVariant,
) -> ProtoEntry {
    ProtoEntry {
        brand,
        name,
        vid,
        pid,
        usage_page,
        usage,
        iface_num,
        kind,
        conn,
        variant,
    }
}

use ConnectionKind::{BluetoothClassic as Bt, Dongle24G as R24, NearLink as NL, UsbWired as Usb};
use DeviceKind::{Earbuds, Gamepad, Headset, Keyboard, Mouse};
use ProtoVariant::*;

/// Master protocol table: exact PIDs are scanned in Pass 0 before wildcard (`0xFFFF`) entries in Pass 1.
pub static PROTOCOLS: &[ProtoEntry] = &[
    // --- GameSir (G7 Pro first-class + Cyclone 2 + Super Nova + Nova 2 Lite) ---
    p("GameSir", "GameSir G7 Pro", 0x3537, 0x109C, 0, 0, -1, Gamepad, R24, GameSirG7ProStream),
    p("GameSir", "GameSir G7 Pro", 0x3537, 0x109B, 0, 0, -1, Gamepad, Usb, GameSirG7ProStream),
    p("GameSir", "GameSir G7 Pro", 0x3537, 0x100A, 0, 0, -1, Gamepad, R24, GameSirG7ProStream),
    p("GameSir", "GameSir G7 Pro", 0x3537, 0x1004, 0, 0, -1, Gamepad, R24, GameSirG7ProStream),
    p("GameSir", "GameSir G7 Pro", 0x3537, 0x1003, 0, 0, -1, Gamepad, Usb, GameSirG7ProStream),
    p("GameSir", "GameSir Controller", 0x3537, 0x6701, 0xFFF0, 0x0040, -1, Gamepad, R24, GameSirCyclone2),
    p("GameSir", "GameSir G7 Pro ZZZ", 0x3537, 0x105D, 0, 0, -1, Gamepad, Usb, GameSirG7ProStream),
    p("GameSir", "GameSir Cyclone 2", 0x3537, 0x100B, 0xFFF0, 0x0040, -1, Gamepad, R24, GameSirCyclone2),
    p("GameSir", "GameSir Cyclone 2", 0x3537, 0x102A, 0xFFF0, 0x0040, -1, Gamepad, R24, GameSirCyclone2),
    p("GameSir", "GameSir Cyclone 2", 0x3537, 0x101D, 0xFFF0, 0x0040, -1, Gamepad, Usb, GameSirCyclone2),
    p("GameSir", "GameSir Cyclone 2", 0x3537, 0x1053, 0xFFF0, 0x0040, -1, Gamepad, R24, GameSirCyclone2),
    p("GameSir", "GameSir Controller", 0x3537, 0xFFFF, 0xFFF0, 0x0040, -1, Gamepad, R24, GameSirCyclone2),
    p("GameSir", "GameSir Super Nova", 0x3537, 0x103E, 0, 0, -1, Gamepad, R24, GameSirSuperNova),
    p("GameSir", "GameSir Super Nova", 0x3537, 0x100E, 0, 0, -1, Gamepad, Usb, GameSirSuperNova),
    p("GameSir", "GameSir Tarantula Pro", 0x3537, 0x1050, 0, 0, -1, Gamepad, R24, GameSirSuperNova),
    p("GameSir", "GameSir Nova 2 Lite", 0x3537, 0x1098, 0xFF7A, 0, -1, Gamepad, R24, GameSirNova2Lite),
    p("GameSir", "GameSir Nova 2 Lite", 0x3537, 0x100F, 0xFF7A, 0, -1, Gamepad, Usb, GameSirNova2Lite),
    p("GameSir", "GameSir Nova Lite 2", 0x3537, 0x1040, 0xFF7A, 0, -1, Gamepad, R24, GameSirNova2Lite),
    p("ATK/VXE", "VXE R1 Wireless", 0x3537, 0x2106, 0xFF02, 0x0002, -1, Mouse, R24, CompxOutput17B),

    // --- Flydigi / Beitong / PlayStation / Switch / 8BitDo / Steam / SHIELD / Luna / SInput ---
    p("Flydigi", "Flydigi Vader 5 Pro", 0x37D7, 0x2401, 0, 0, -1, Gamepad, R24, FlydigiV2Vendor),
    p("Flydigi", "Flydigi Apex 5", 0x37D7, 0x2501, 0, 0, -1, Gamepad, R24, FlydigiV2Vendor),
    p("Flydigi", "Flydigi Apex 6", 0x37D7, 0x2502, 0, 0, -1, Gamepad, R24, FlydigiV2Vendor),
    p("Flydigi", "Flydigi Controller", 0x045E, 0xFFFF, 0xFFA0, 0, -1, Gamepad, R24, FlydigiV2Vendor),
    p("Flydigi", "Flydigi Vader/Apex", 0x04B4, 0x2412, 0, 0, -1, Gamepad, R24, FlydigiV1DInput),
    p("Flydigi", "Flydigi Vader/Apex", 0x04B4, 0x2411, 0, 0, -1, Gamepad, R24, FlydigiV1DInput),
    p("Beitong", "Beitong Kunpeng KP40", 0x20BC, 0x515C, 0x00FF, 0x0003, -1, Gamepad, R24, BeitongKp40),
    p("Beitong", "Beitong KP20", 0x20BC, 0x5128, 0x00FF, 0x0003, -1, Gamepad, R24, BeitongKp20Cipher),
    p("Beitong", "Beitong Kunpeng", 0x20BC, 0xFFFF, 0x00FF, 0x0003, -1, Gamepad, R24, BeitongKp40),
    p("Sony", "DualSense", 0x054C, 0x0CE6, 0x0001, 0x0005, -1, Gamepad, Usb, DualSense),
    p("Sony", "DualSense Edge", 0x054C, 0x0DF2, 0x0001, 0x0005, -1, Gamepad, Usb, DualSense),
    p("Sony", "DualShock 4", 0x054C, 0x05C4, 0x0001, 0x0005, -1, Gamepad, Usb, DualShock4),
    p("Sony", "DualShock 4 v2", 0x054C, 0x09CC, 0x0001, 0x0005, -1, Gamepad, Usb, DualShock4),
    p("Sony", "DualShock 4 Wireless", 0x054C, 0x0BA0, 0x0001, 0x0005, -1, Gamepad, R24, DualShock4),
    p("Nintendo", "Switch Pro Controller", 0x057E, 0x2009, 0x0001, 0x0005, -1, Gamepad, Bt, SwitchPro),
    p("Nintendo", "Joy-Con (L)", 0x057E, 0x2006, 0x0001, 0x0005, -1, Gamepad, Bt, SwitchPro),
    p("Nintendo", "Joy-Con (R)", 0x057E, 0x2007, 0x0001, 0x0005, -1, Gamepad, Bt, SwitchPro),
    p("8BitDo", "8BitDo Controller", 0x2DC8, 0xFFFF, 0x0001, 0x0005, -1, Gamepad, R24, EightBitDo),
    p("Valve", "Steam Controller", 0x28DE, 0x1304, 0, 0, -1, Gamepad, R24, Steam2025),
    p("Valve", "Steam Controller", 0x28DE, 0x1305, 0, 0, -1, Gamepad, R24, Steam2025),
    p("NVIDIA", "SHIELD Controller", 0x0955, 0x7214, 0, 0, -1, Gamepad, Bt, NvidiaShield),
    p("Amazon", "Luna Controller", 0x0171, 0x0419, 0, 0, -1, Gamepad, Bt, AmazonLuna),
    p("SInput", "SInput Controller", 0x2E8A, 0x10C6, 0, 0, -1, Gamepad, Bt, SInput),
    p("SInput", "SInput Controller", 0x38D2, 0x1014, 0, 0, -1, Gamepad, Bt, SInput),

    // --- Razer ---
    p("Razer", "Razer BlackShark V2 Pro", 0x1532, 0x0528, 0xFF00, 0x0001, -1, Headset, R24, RazerBsV2_2020),
    p("Razer", "Razer BlackShark V2 Pro", 0x1532, 0x0555, 0xFF00, 0, -1, Headset, R24, RazerPaHeadset),
    p("Razer", "Razer BlackShark V2 Pro", 0x1532, 0x0556, 0xFF00, 0, -1, Headset, R24, RazerPaHeadset),
    p("Razer", "Razer Barracuda Pro", 0x1532, 0x053A, 0xFF00, 0, -1, Headset, R24, RazerPaHeadset),
    p("Razer", "Razer Barracuda X", 0x1532, 0x0536, 0xFF00, 0, -1, Headset, R24, RazerPaHeadset),
    p("Razer", "Razer BlackShark", 0x1532, 0x0583, 0xFF00, 0, -1, Headset, R24, RazerPaHeadset),
    p("Razer", "Razer BlackShark V3", 0x1532, 0x057A, 0xFF14, 0, -1, Headset, R24, RazerPaHeadset),
    p("Razer", "Razer Wireless Mouse", 0x1532, 0xFFFF, 0x0001, 0x0002, -1, Mouse, R24, Razer90Mouse),
    p("Razer", "Razer Wireless Keyboard", 0x1532, 0xFFFF, 0x0001, 0x0006, 2, Keyboard, R24, Razer90KbWireless),

    // --- Arbiter Akitsu (before Lamzu on 373E!) & Sinowealth 65B ---
    p("Arbiter", "Arbiter Studio Akitsu", 0x373E, 0x0009, 0xFFFF, 0, -1, Mouse, Usb, ArbiterAkitsu),
    p("Arbiter", "Arbiter Studio Akitsu", 0x373E, 0x000A, 0xFFFF, 0, -1, Mouse, R24, ArbiterAkitsu),
    p("Arbiter", "Arbiter Akitsu 3950", 0x373E, 0x0038, 0xFFFF, 0, -1, Mouse, Usb, ArbiterAkitsu),
    p("Arbiter", "Arbiter Akitsu 3950", 0x373E, 0x0039, 0xFFFF, 0, -1, Mouse, R24, ArbiterAkitsu),
    p("Arbiter", "Arbiter Akitsu Medium", 0x373E, 0x0066, 0xFFFF, 0, -1, Mouse, Usb, ArbiterAkitsu),
    p("Arbiter", "Arbiter Akitsu Medium", 0x373E, 0x0067, 0xFFFF, 0, -1, Mouse, R24, ArbiterAkitsu),
    p("Glorious", "Glorious Model O Wireless", 0x258A, 0x2022, 0xFFA0, 0, -1, Mouse, R24, Sinowealth65B),
    p("WLmouse", "WLmouse Beast X", 0x36A7, 0xFFFF, 0xFFFF, 0, -1, Mouse, R24, Sinowealth65B),
    p("G-Wolves", "G-Wolves 8K Mouse", 0x33E4, 0xFFFF, 0xFFFF, 0, -1, Mouse, R24, Sinowealth65B),
    p("LAMZU", "LAMZU Maya X", 0x373E, 0xFFFF, 0xFFFF, 0, 2, Mouse, R24, Sinowealth65B),
    p("LAMZU", "LAMZU Inca", 0x37B0, 0xFFFF, 0xFFFF, 0, 2, Mouse, R24, Sinowealth65B),
    p("ThundeRobot", "ThundeRobot X7s", 0x3973, 0xFFFF, 0xFFA0, 0x0002, -1, Mouse, R24, Sinowealth65B),
    p("MCHOSE", "MCHOSE A5 Pro Max", 0x2023, 0xFFFF, 0xFFFF, 0, -1, Mouse, R24, Sinowealth65B),

    // --- Endgame Gear 4K & Compx 17B ---
    p("Endgame Gear", "Endgame Gear 4K Mouse", 0x3367, 0x1970, 0xFF01, 0x0002, -1, Mouse, R24, Endgame4KDongle),
    p("Endgame Gear", "Endgame Gear XM2we", 0x3367, 0x1961, 0xFF02, 0x0002, -1, Mouse, R24, CompxFeature17B),
    p("Bytech/AULA", "2.4G Wireless Keyboard", 0x3554, 0xFA09, 0xFF02, 0x0002, -1, Keyboard, R24, MchoseBy20B),
    p("Scyrox", "Scyrox Wireless Mouse", 0x3554, 0xF5F4, 0xFF02, 0x0002, -1, Mouse, R24, CompxOutput17B),
    p("Scyrox", "Scyrox Wireless Mouse", 0x3554, 0xF5F7, 0xFF02, 0x0002, -1, Mouse, R24, CompxOutput17B),
    p("Scyrox", "Scyrox Wireless Mouse", 0x3554, 0xF517, 0xFF02, 0x0002, -1, Mouse, R24, CompxOutput17B),
    p("AJAZZ", "AJAZZ AJ199", 0x25A7, 0xFA7C, 0xFF02, 0x0002, -1, Mouse, R24, CompxFeature17B),
    p("AJAZZ", "AJAZZ AJ199", 0x25A7, 0xFA7B, 0xFF02, 0x0002, -1, Mouse, Usb, CompxFeature17B),
    p("Dareu", "Dareu A950 / A955", 0x260D, 0x1074, 0, 0, -1, Mouse, R24, CompxFeature17B),
    p("Dareu", "Dareu A955", 0x260D, 0x1097, 0, 0, -1, Mouse, Usb, CompxFeature17B),
    p("Dareu", "Dareu A950", 0x260D, 0x1084, 0, 0, -1, Mouse, Usb, CompxFeature17B),
    p("Dareu", "Dareu A98 Keyboard", 0x260D, 0x0037, 0x000C, 0x0001, -1, Keyboard, R24, DareuTgKb),
    p("Dareu", "Dareu Wireless Mouse", 0x260D, 0xFFFF, 0, 0, -1, Mouse, R24, CompxFeature17B),
    p("Pulsar", "Pulsar Wireless Mouse", 0x3710, 0xFFFF, 0xFF02, 0x0002, -1, Mouse, R24, CompxOutput17B),
    p("Hitscan", "Hitscan Hyperlight", 0x3770, 0xFFFF, 0xFF02, 0x0002, -1, Mouse, R24, CompxOutput17B),
    p("i-Rocks", "i-Rocks M31R", 0x14A5, 0xFFFF, 0xFF02, 0x0002, -1, Mouse, R24, CompxFeature17B),
    p("HECATE", "HECATE Wireless Mouse", 0x35BB, 0xFFFF, 0xFF02, 0x0002, -1, Mouse, R24, CompxOutput17B),
    p("Compx", "Wireless Mouse", 0x3554, 0xFFFF, 0xFF02, 0x0002, -1, Mouse, R24, CompxOutput17B),
    p("ATK/VXE", "ATK/VXE Wireless Mouse", 0x3554, 0xFFFF, 0xFF04, 0x0002, -1, Mouse, R24, CompxOutput17B),

    // --- ATK / VXE / VGN ---
    p("VGN", "VGN Dragonfly King", 0x372E, 0x10AC, 0, 0, -1, Mouse, R24, VgnKing),
    p("VGN", "VGN Dragonfly King", 0x372E, 0x10AD, 0, 0, -1, Mouse, Usb, VgnKing),
    p("VGN", "VGN ZHOU Headset", 0x372E, 0x10BB, 0, 0, 3, Headset, R24, VgnZhou),
    p("VGN", "VGN Falcon 3 / F1 V2", 0x391D, 0x102E, 0, 0, -1, Mouse, R24, VgnLdms),
    p("VGN", "VGN Falcon 3 / F1 V2", 0x391D, 0x1A2A, 0, 0, -1, Mouse, R24, VgnLdms),
    p("VGN", "VGN Siren V2", 0x391D, 0x0003, 0, 0, 3, Headset, R24, VgnSirenV2),
    p("VGN", "VGN Siren V2", 0x391D, 0x0006, 0, 0, 3, Headset, R24, VgnSirenV2),
    p("ATK/VGN", "VGN V75X / VXE75", 0x320F, 0x5088, 0xFF1C, 0x0092, -1, Keyboard, R24, AtkEvision),
    p("ATK/VGN", "VGN V75X / VXE75", 0x320F, 0x5055, 0xFF1C, 0x0092, -1, Keyboard, Usb, AtkEvision),
    p("ATK/VXE", "ATK NearLink Mouse", 0x373B, 0xFFFF, 0xFFB2, 0x0001, -1, Mouse, NL, AtkEvision),
    p("ATK/VXE", "ATK HOLTEK Mouse", 0x373B, 0xFFFF, 0xFF10, 0x0001, -1, Mouse, R24, AtkHoltek),
    p("ATK/VXE", "ATK Nordic 54L15", 0x373B, 0xFFFF, 0xFF05, 0, -1, Mouse, R24, Atk54L15),
    p("ATK/VXE", "ATK nRF52840", 0x373B, 0xFFFF, 0xFF02, 0, -1, Mouse, R24, Atk52840),
    p("ATK/VXE", "ATK/VXE Mouse", 0x373B, 0xFFFF, 0xFF04, 0, -1, Mouse, R24, AtkMouseInfo),
    p("ATK/VXE", "ATK/VXE Mouse", 0x373B, 0xFFFF, 0xFFA0, 0x0002, -1, Mouse, R24, AtkMouseInfo),
    p("ATK/VXE", "ATK/VXE Mouse", 0x373B, 0xFFFF, 0xFF88, 0x0088, -1, Mouse, R24, AtkMouseInfo),
    p("ATK/VXE", "ATK EVision Keyboard", 0x373B, 0xFFFF, 0xFF1C, 0x0092, -1, Keyboard, R24, AtkEvision),
    p("ATK/VXE", "ATK HFD Keyboard", 0x373B, 0xFFFF, 0xFF60, 0x0061, -1, Keyboard, R24, AtkHfdKb),
    p("ATK/VXE", "ATK HFD Keyboard", 0x373B, 0xFFFF, 0xFF00, 0, -1, Keyboard, R24, AtkHfdKb),

    // --- ASUS ROG / TUF ---
    p("ASUS ROG", "ROG Strix Go 2.4", 0x0B05, 0x18D6, 0, 0, -1, Headset, R24, RogAvneraHs),
    p("ASUS TUF", "TUF Gaming H3 Wireless", 0x0B05, 0x1963, 0, 0, -1, Headset, R24, RogAvneraHs),
    p("ASUS ROG", "ROG OMNI Mouse", 0x0B05, 0x1ACE, 0xFF01, 0, 2, Mouse, R24, RogOmniMouse),
    p("ASUS ROG", "ROG OMNI Keyboard", 0x0B05, 0x1ACE, 0xFF00, 0, 2, Keyboard, R24, RogOmniKb),
    p("ASUS ROG", "ROG Harpe II Ace", 0x0B05, 0x1AD0, 0, 0, 2, Mouse, R24, RogOmniMouse),
    p("ASUS ROG", "ROG Azoth", 0x0B05, 0x1A85, 0xFF00, 0, -1, Keyboard, R24, RogKb1201),
    p("ASUS ROG", "ROG Azoth Extreme", 0x0B05, 0x1B3F, 0xFF00, 0, -1, Keyboard, R24, RogKb1201),
    p("ASUS ROG", "ROG Strix Scope II 96", 0x0B05, 0x1AAE, 0xFF00, 0, -1, Keyboard, R24, RogKb1201),
    p("ASUS ROG", "ROG Falchion", 0x0B05, 0x193E, 0xFF00, 0, -1, Keyboard, R24, RogKb1201),
    p("ASUS ROG", "ROG Falchion RX", 0x0B05, 0x1B04, 0xFF00, 0, -1, Keyboard, R24, RogKb1201),
    p("ASUS ROG", "ROG Wireless Mouse", 0x0B05, 0xFFFF, 0xFF00, 0, 0, Mouse, R24, RogDirect1207),
    p("ASUS ROG", "ROG Wireless Keyboard", 0x0B05, 0xFFFF, 0xFF00, 0, -1, Keyboard, R24, RogKb1201),

    // --- Corsair ---
    p("Corsair", "Corsair K65 PLUS Wireless", 0x1B1C, 0x2B07, 0xFF42, 0x0001, -1, Keyboard, R24, CorsairBragi),
    p("Corsair", "Corsair Dark Core Pro SE", 0x1B1C, 0x1B7F, 0xFF42, 0x0001, -1, Mouse, R24, CorsairBragi),
    p("Corsair", "Corsair M75 Wireless", 0x1B1C, 0x1BDC, 0xFF42, 0x0001, -1, Mouse, R24, CorsairBragi),
    p("Corsair", "Corsair Void v2 Wireless", 0x1B1C, 0x2A08, 0, 0, 4, Headset, R24, CorsairBragi),
    p("Corsair", "Corsair Virtuoso Max", 0x1B1C, 0x2A02, 0, 0, 4, Headset, R24, CorsairBragi),
    p("Corsair", "Corsair HS80 Max", 0x1B1C, 0x0A97, 0, 0, 4, Headset, R24, CorsairBragi),
    p("Corsair", "Corsair Virtuoso RGB", 0x1B1C, 0x0A40, 0xFF42, 0x0001, -1, Headset, R24, CorsairBragi),
    p("Corsair", "Corsair Virtuoso XT", 0x1B1C, 0x0A64, 0xFF42, 0x0001, -1, Headset, R24, CorsairBragi),
    p("Corsair", "Corsair Slipstream", 0x1B1C, 0xFFFF, 0xFF42, 0, -1, Mouse, R24, CorsairBragi),
    p("Corsair", "Corsair Void Elite", 0x1B1C, 0xFFFF, 0xFFC5, 0x0001, -1, Headset, R24, CorsairVoidElite),
    p("Corsair", "Corsair Legacy Wireless", 0x1B1C, 0xFFFF, 0xFFC0, 0, -1, Mouse, R24, CorsairLegacyNxp),

    // --- SteelSeries ---
    p("SteelSeries", "SteelSeries Rival 3 Wireless", 0x1038, 0x1830, 0xFFC0, 0, -1, Mouse, R24, SsRival3),
    p("SteelSeries", "SteelSeries Rival 3 Gen 2", 0x1038, 0x1872, 0xFFC0, 0, -1, Mouse, R24, SsRival3),
    p("SteelSeries", "SteelSeries Apex Pro TKL", 0x1038, 0x1644, 0xFFC0, 0x0001, 3, Keyboard, R24, SsApexPro),
    p("SteelSeries", "SteelSeries Apex Pro Mini", 0x1038, 0x1624, 0xFFC0, 0x0001, 3, Keyboard, R24, SsApexPro),
    p("SteelSeries", "Arctis Nova Pro", 0x1038, 0x12E0, 0xFFC0, 0, -1, Headset, R24, SsNovaPro),
    p("SteelSeries", "Arctis Nova Pro", 0x1038, 0x12E5, 0xFFC0, 0, -1, Headset, R24, SsNovaPro),
    p("SteelSeries", "Arctis Nova Elite", 0x1038, 0x2244, 0xFFC0, 0, 3, Headset, R24, SsNovaElite),
    p("SteelSeries", "Arctis GameBuds", 0x1038, 0x230A, 0xFFC0, 0x0001, 3, Earbuds, R24, SsGameBuds),
    p("SteelSeries", "Arctis GameBuds X", 0x1038, 0x2317, 0xFFC0, 0x0001, 3, Earbuds, R24, SsGameBuds),
    p("SteelSeries", "Arctis Nova 5", 0x1038, 0x2232, 0xFFC0, 0x0001, 3, Headset, R24, SsNova5),
    p("SteelSeries", "Arctis Nova 5X", 0x1038, 0x2253, 0xFFC0, 0x0001, 3, Headset, R24, SsNova5),
    p("SteelSeries", "Arctis 7+", 0x1038, 0x220E, 0xFFC0, 0x0001, 3, Headset, R24, SsArctis7Plus),
    p("SteelSeries", "Arctis 1 Wireless", 0x1038, 0x12B3, 0xFF43, 0x0202, 3, Headset, R24, SsArctis1),
    p("SteelSeries", "Arctis 7X", 0x1038, 0x12D7, 0xFF43, 0x0202, 3, Headset, R24, SsArctis1),
    p("SteelSeries", "Arctis 7", 0x1038, 0x12AD, 0, 0, 5, Headset, R24, SsArctis7),
    p("SteelSeries", "Arctis 7", 0x1038, 0x1260, 0, 0, 5, Headset, R24, SsArctis7),
    p("SteelSeries", "Arctis 9", 0x1038, 0x12C2, 0, 0, 0, Headset, R24, SsArctis9),
    p("SteelSeries", "Arctis Nova 7", 0x1038, 0xFFFF, 0xFFC0, 0, 3, Headset, R24, SsNova7),
    p("SteelSeries", "SteelSeries Aerox Wireless", 0x1038, 0xFFFF, 0xFFC0, 0, -1, Mouse, R24, SsAerox),

    // --- HyperX ---
    p("HyperX", "HyperX Cloud II", 0x03F0, 0x0696, 0xFF90, 0x0303, -1, Headset, R24, HxGen1),
    p("HyperX", "HyperX Cloud II", 0x03F0, 0x018B, 0xFF90, 0x0303, -1, Headset, R24, HxGen1),
    p("HyperX", "HyperX Cloud II Wireless", 0x0951, 0x1718, 0xFF13, 0x0001, -1, Headset, R24, HxKingston),
    p("HyperX", "HyperX Cloud III", 0x03F0, 0x05B7, 0xFF13, 0x0001, -1, Headset, R24, HxGen2),
    p("HyperX", "HyperX Cloud III", 0x03F0, 0x0C9D, 0xFF13, 0x0001, -1, Headset, R24, HxGen2),
    p("HyperX", "HyperX Cloud II Core", 0x03F0, 0x0995, 0xFF13, 0x0001, -1, Headset, R24, HxGen2),
    p("HyperX", "Pulsefire Haste 2", 0x03F0, 0x0D97, 0xFF00, 0, 2, Mouse, R24, HxHaste2),
    p("HyperX", "Pulsefire Haste 2", 0x03F0, 0x0F98, 0xFF00, 0, 2, Mouse, R24, HxHaste2),
    p("HyperX", "HyperX Cloud III S", 0x03F0, 0x02CC, 0, 0, -1, Headset, R24, HxCloud3S),
    p("HyperX", "HyperX Cloud Alpha 2", 0x03F0, 0x08BE, 0xFF13, 0xFF00, -1, Headset, R24, HxAlpha2),
    p("HyperX", "HyperX Cloud Alpha Wireless", 0x03F0, 0x098D, 0xFF43, 0x0202, 3, Headset, R24, HxAlphaWireless),
    p("HyperX", "HyperX Cloud Flight", 0x0951, 0x16C4, 0, 0, -1, Headset, R24, HxFlight),
    p("HyperX", "HyperX Cloud Flight", 0x0951, 0x1723, 0, 0, -1, Headset, R24, HxFlight),
    p("HyperX", "HyperX Wireless Headset", 0x03F0, 0xFFFF, 0xFF13, 0, -1, Headset, R24, HxAiroha),
    p("HyperX", "HyperX Wireless Headset", 0x0951, 0xFFFF, 0xFF13, 0, -1, Headset, R24, HxAiroha),

    // --- Rapoo (Gen2 Report 7 zero-write + Gen1 0xBA + Vision AP + KB 0xBD) ---
    p("Rapoo", "Rapoo V700DIY Keyboard", 0x24AE, 0x1924, 0, 0, -1, Keyboard, R24, RapooKbBd),
    p("Rapoo", "Rapoo MT760 NL", 0x24AE, 0x186A, 0, 0, -1, Mouse, NL, RapooGen1Ba),
    p("Rapoo", "Rapoo VT9 Pro 4K", 0x24AE, 0x1601, 0, 0, -1, Mouse, R24, RapooGen1Ba),
    p("Rapoo", "Rapoo VT9 Pro", 0x24AE, 0x185A, 0, 0, -1, Mouse, R24, RapooGen1Ba),
    p("Rapoo", "Rapoo VT9 Air", 0x24AE, 0x1200, 0, 0, -1, Mouse, R24, RapooGen1Ba),
    p("Rapoo", "Rapoo VT9 Air", 0x24AE, 0x4400, 0, 0, -1, Mouse, Usb, RapooGen1Ba),
    p("Rapoo", "Rapoo Gen2 Wireless Mouse", 0x24AE, 0xFFFF, 0xFF00, 0x0002, -1, Mouse, R24, RapooMouseR7),
    p("Rapoo", "Rapoo Gen2 Wireless Mouse", 0x24AE, 0xFFFF, 0xFF00, 0x000E, -1, Mouse, R24, RapooMouseR7),
    p("Rapoo", "Rapoo Wireless Mouse", 0x24AE, 0xFFFF, 0xFF00, 0x0001, -1, Mouse, R24, RapooGen1Ba),
    p("Rapoo", "Rapoo Vision Mouse", 0x24AE, 0xFFFF, 0xFF01, 0, -1, Mouse, R24, RapooVisionAp),

    // --- MCHOSE ---
    p("MCHOSE", "MCHOSE V9 / X9 Headset", 0x3837, 0x6045, 0, 0, -1, Headset, R24, MchoseV9Hs),
    p("MCHOSE", "MCHOSE G87 / K87 V3", 0x3837, 0x1015, 0xFF80, 0x0001, -1, Keyboard, R24, MchoseQhwKb),
    p("MCHOSE", "MCHOSE G87 / K87 V3", 0x3837, 0x2029, 0xFF80, 0x0001, -1, Keyboard, R24, MchoseQhwKb),
    p("MCHOSE", "MCHOSE Wireless Mouse", 0x3837, 0xFFFF, 0xFF00, 0, -1, Mouse, R24, MchoseHid4D),
    p("MCHOSE", "MCHOSE M7 / A7 / L7", 0x5253, 0xFFFF, 0, 0, -1, Mouse, R24, MchoseM7),
    p("MCHOSE", "MCHOSE G3 / G7", 0x413D, 0xFFFF, 0, 0, -1, Mouse, R24, MchoseG7),

    // --- ZOWIE / VAXEE / Finalmouse / Ninjutso / Sprime ---
    p("ZOWIE", "ZOWIE EC-CW", 0x04A5, 0x8006, 0, 0, -1, Mouse, R24, ZowieEcCw),
    p("ZOWIE", "ZOWIE EC-CW", 0x04A5, 0x8005, 0, 0, -1, Mouse, Usb, ZowieEcCw),
    p("ZOWIE", "ZOWIE U2", 0x04A5, 0x8008, 0xFF03, 0, -1, Mouse, R24, ZowieDwSplit),
    p("ZOWIE", "ZOWIE DW Wireless", 0x04A5, 0x800A, 0xFF03, 0, -1, Mouse, R24, ZowieDwSplit),
    p("VAXEE", "VAXEE Wireless Mouse", 0x3057, 0xFFFF, 0, 0, -1, Mouse, R24, VaxeeF0E),
    p("Finalmouse", "Finalmouse UltralightX", 0x361D, 0xFFFF, 0, 0, -1, Mouse, R24, FinalmouseUlx),
    p("Ninjutso", "Ninjutso Sora V2", 0x1915, 0xAE1C, 0xFFA0, 0x0001, -1, Mouse, R24, NinjutsoV2Sprime),
    p("Ninjutso", "Ninjutso Sora V2", 0x1915, 0xAE11, 0xFFA0, 0x0001, -1, Mouse, Usb, NinjutsoV2Sprime),
    p("Sprime", "Sprime PM1", 0x1915, 0xAC1C, 0xFFA0, 0x0001, -1, Mouse, R24, NinjutsoV2Sprime),
    p("Sprime", "Sprime PM1", 0x1915, 0xAD8C, 0xFFA0, 0x0001, -1, Mouse, R24, NinjutsoV2Sprime),
    p("Ninjutso", "Ninjutso Sora V3", 0x093A, 0xEB02, 0, 0, -1, Mouse, R24, NinjutsoV3),
    p("Ninjutso", "Ninjutso Ten", 0x093A, 0xEB01, 0, 0, -1, Mouse, R24, NinjutsoV3),

    // --- Keychron / WOB / PMO / Cherry / RK / AULA / Domestic ---
    p("Keychron", "Keychron Wireless Keyboard", 0x3434, 0xD028, 0, 0, -1, Keyboard, R24, KeychronKb),
    p("Keychron", "Keychron Wireless Keyboard", 0x3434, 0xD048, 0, 0, -1, Keyboard, R24, KeychronKb),
    p("Keychron", "Keychron 1K Mouse", 0x3434, 0xFFFF, 0x008C, 0x0001, -1, Mouse, R24, KeychronMouse1K),
    p("Keychron", "Keychron 4K Mouse", 0x3434, 0xFFFF, 0xFF0A, 0x0001, -1, Mouse, R24, KeychronMouse4K8K),
    p("Keychron", "Keychron 8K Mouse", 0x3434, 0xFFFF, 0xFFC1, 0x0001, -1, Mouse, R24, KeychronMouse4K8K),
    p("WOBKEY", "Rainy75 V2", 0x36B0, 0x3071, 0xFF60, 0x0061, -1, Keyboard, R24, WobRainy75V2),
    p("WOBKEY", "Rainy75 V2", 0x36B0, 0x3075, 0xFF60, 0x0061, -1, Keyboard, Usb, WobRainy75V2),
    p("PMO", "PMO Aurora80 / WAVE 75", 0x36B0, 0x3002, 0xFF60, 0x0061, -1, Keyboard, R24, PmoWave75),
    p("PMO", "PMO WAVE 75", 0x36B0, 0x3009, 0xFF60, 0x0061, -1, Keyboard, R24, PmoWave75),
    p("WOBKEY", "Rainy S1 Mouse", 0x3151, 0x5043, 0, 0, -1, Mouse, R24, RongyuanF7),
    p("Akko/MonsGeek", "Wireless Device", 0x3151, 0xFFFF, 0xFFFF, 0x0002, -1, Keyboard, R24, RongyuanF7),
    p("Cherry", "CHERRY MX 3.0S Wireless", 0x046A, 0x00EA, 0xFF1C, 0x0092, -1, Keyboard, R24, CherryMx30S),
    p("Cherry", "CHERRY MX 3.0S Wireless", 0x046A, 0x00E3, 0xFF1C, 0x0092, -1, Keyboard, Usb, CherryMx30S),
    p("AJAZZ", "AJAZZ AK820 Max", 0x1A2C, 0x8FFF, 0, 0, -1, Keyboard, R24, SemicoAa55),
    p("RK/Bytech", "RK 2.4G Keyboard", 0x258A, 0xFFFF, 0xFF02, 0x0002, -1, Keyboard, R24, MchoseBy20B),
    p("EWEADN", "EWEADN A5 Wireless", 0x258A, 0x0138, 0xFF02, 0x0002, -1, Mouse, R24, BycomboG5Ms),
    p("AULA", "AULA SC580", 0x089D, 0x062F, 0xFF00, 0x0001, -1, Mouse, R24, AulaSc580),
    p("AULA/LANGTU", "Wireless Keyboard", 0x05AC, 0x024F, 0, 0, 3, Keyboard, R24, Langtu20),
    p("AULA/GANSS", "Wireless Keyboard", 0x0C45, 0xFEFE, 0xFF60, 0x0061, -1, Keyboard, R24, AulaKbdAa),
    p("Delux", "Delux M618XSD", 0x320F, 0x221D, 0, 0, -1, Mouse, R24, DeluxM618),
    p("Delux", "Delux M800 Pro", 0x248A, 0x5B2F, 0, 0, -1, Mouse, R24, DeluxM800),
    p("EWEADN", "EWEADN X23 Pro", 0x04F3, 0x026F, 0, 0, -1, Mouse, R24, EweadnYdx),
    p("LEOBOG/AJAZZ", "Wireless Mouse", 0x249A, 0x5C2F, 0xFF01, 0x0010, -1, Mouse, R24, Eweadn30),
    p("Valkyrie", "VK Wireless Mouse", 0x374A, 0xFFFF, 0, 0, -1, Mouse, R24, ValkyriePar),
    p("Machenike", "Machenike / ThundeRobot", 0x369B, 0xFFFF, 0, 0, -1, Mouse, R24, MachenikeIton),
    p("INCOTT", "INCOTT G23 / G24", 0x093A, 0x522C, 0xFF05, 0x0001, -1, Mouse, R24, Incott09),
    p("Attack Shark", "Attack Shark / Inphic", 0x1D57, 0xFFFF, 0x000A, 0, -1, Mouse, R24, BekenPush),
    p("CHAOS", "CHAOS Wireless Mouse", 0x1915, 0xFFFF, 0xFF0A, 0, -1, Mouse, R24, ChaosM2),
    p("DURGOD", "Durgod Wireless Keyboard", 0x25AA, 0xFFFF, 0, 0, -1, Keyboard, R24, Durgod82),
    p("MSI", "MSI VERSA 300 Elite", 0x0DB0, 0x9E22, 0xFF0D, 0x00B0, -1, Mouse, R24, MsiVersa),
    p("MSI", "MSI VERSA PRO", 0x0DB0, 0x1FC6, 0x00FF, 0x0001, -1, Mouse, R24, MsiVersa),
    p("Cooler Master", "MM712 / MM731", 0x2516, 0x01B7, 0xFF0A, 0, -1, Mouse, R24, CmMm712),
    p("NZXT", "NZXT Lift Elite", 0x1E71, 0x2101, 0, 0, -1, Mouse, R24, NzxtLift),
    p("Alienware", "Alienware Pro Keyboard", 0x413C, 0x211D, 0, 0, -1, Keyboard, R24, AlienwareKb),
    p("Alienware", "Alienware AW920H", 0x413C, 0xA515, 0xFF13, 0x0001, 5, Headset, R24, AlienwareAw920H),
    p("Fractal", "Fractal Scape", 0x36BC, 0x0001, 0xFF00, 0x0001, -1, Headset, R24, FractalScape),
    p("Fractal", "Fractal Scape", 0x36BC, 0x2001, 0xFF00, 0x0001, -1, Headset, Usb, FractalScape),
    p("Sony", "Sony INZONE H9 II", 0x054C, 0x0FA8, 0xFF04, 0, -1, Headset, R24, SonyInzoneHci),
    p("Sony", "Sony INZONE H5", 0x054C, 0x0EBF, 0xFF04, 0, -1, Headset, R24, SonyInzoneHci),
    p("Sony", "Sony INZONE Buds", 0x054C, 0x0EC2, 0xFF04, 0, -1, Earbuds, R24, SonyInzoneHci),
    p("Sony", "Sony PULSE 3D", 0x054C, 0x0D5E, 0, 0, -1, Headset, R24, SonyPulse3D),
    p("Logitech", "Astro A50 Gen 5", 0x046D, 0x0B1C, 0xFF32, 0x0074, -1, Headset, R24, AudezeMaxwell),
    p("Audeze", "Audeze Maxwell", 0x3329, 0x4B19, 0, 0, -1, Headset, R24, AudezeMaxwell),
    p("Audeze", "Audeze Maxwell", 0x3329, 0x4B1A, 0, 0, -1, Headset, R24, AudezeMaxwell),
    p("JBL", "JBL Quantum 810", 0x0ECB, 0x2069, 0, 0, -1, Headset, R24, JblFeature),
    p("JBL", "JBL Quantum 910", 0x0ECB, 0x2088, 0, 0, -1, Headset, R24, JblFeature),
    p("Poly", "Poly BT600 Headset", 0x047F, 0x02EE, 0xFFA2, 0x0003, -1, Headset, R24, PolyBt600),
    p("MOONDROP", "MOONDROP GM01 Pro", 0x35D8, 0x0133, 0, 0, -1, Headset, R24, MoondropGm01),
    p("iKF", "iKF Wireless Headset", 0x38B1, 0xFFFF, 0, 0, -1, Headset, R24, IkfLinkCodec),
    p("Jieli", "2.4G Wireless Headset", 0x3654, 0xFFFF, 0, 0, -1, Headset, R24, JieliRcsp),

    // --- Universal VIA / QMK Raw HID Battery (`0xFF60:0x0061`) last in Pass 1 ---
    p("VIA/QMK", "VIA Wireless Keyboard", 0xFFFF, 0xFFFF, 0xFF60, 0x0061, -1, Keyboard, R24, ViaRawHid),
];

pub fn matches_iface(e: &ProtoEntry, info: &HidInterfaceInfo) -> bool {
    // Hardware safety guard: GameSir G8 Plus (3537:1014) XInput rumble motor sits on endpoint 0x02; never probe it.
    if info.vid == 0x3537 && info.pid == 0x1014 {
        return false;
    }
    if e.vid != 0xFFFF && e.vid != info.vid {
        return false;
    }
    if e.pid != 0xFFFF && e.pid != info.pid {
        return false;
    }
    if e.usage_page != 0 && e.usage_page != info.usage_page {
        return false;
    }
    if e.usage != 0 && e.usage != info.usage {
        return false;
    }
    if e.iface_num >= 0 && e.iface_num != info.interface_num {
        return false;
    }
    true
}

/// Pure decoder for GameSir G7 Pro Report `0x10` (`buf[0] == 0x10 && buf[4] == 0xE0`):
/// byte 32 = charging flag (`0`/`1`), byte 33 = battery percentage (`0..=100`).
pub fn parse_gamesir_g7_pro_frame(buf: &[u8], is_wired_pid: bool, out: &mut RawReading) -> bool {
    if buf.len() < 34 || buf[0] != 0x10 || buf[4] != 0xE0 {
        return false;
    }
    let chg_flag = buf[32];
    let pct = buf[33];
    if pct > 100 || chg_flag > 1 {
        return false;
    }
    out.battery_percent = Some(pct);
    out.power_state = if chg_flag == 1 {
        PowerState::Charging
    } else if is_wired_pid && pct >= 100 {
        PowerState::Full
    } else {
        PowerState::Discharging
    };
    true
}

pub fn build_razer90(tx_id: u8, cmd_id: u8) -> [u8; 91] {
    let mut out = [0u8; 91];
    out[0] = 0x00;
    let f = &mut out[1..];
    f[1] = tx_id;
    f[5] = 0x02;
    f[6] = 0x07;
    f[7] = cmd_id;
    f[88] = crc_xor(f, 2, 87);
    out
}

pub fn parse_razer90(buf: &[u8], expected_cmd: u8) -> Option<(u8, u8)> {
    if buf.len() < 90 {
        return None;
    }
    let f = if buf.len() >= 91
        && buf[7] == 0x07
        && buf[8] == expected_cmd
        && !(buf[6] == 0x07 && buf[7] == expected_cmd)
    {
        &buf[1..]
    } else {
        buf
    };
    if f[2] != 0 || f[3] != 0 || f[6] != 0x07 || f[7] != expected_cmd {
        return None;
    }
    Some((f[0], f[9]))
}

pub fn build_compx(cmd: u8) -> [u8; 17] {
    let mut out = [0u8; 17];
    out[0] = 0x08;
    out[1] = cmd;
    out[16] = crc_compx(&out);
    out
}

pub fn parse_compx(buf: &[u8], out: &mut RawReading) -> bool {
    if buf.len() < 17 || !matches!(buf[0], 0x08 | 0x09) || buf[1] != 0x04 {
        return false;
    }
    let expected = crc_compx(buf);
    let mut alt = [0u8; 16];
    alt.copy_from_slice(&buf[..16]);
    alt[0] = 0x08;
    let expected_alt = crc_compx(&alt);
    let expected_no_rid = expected.wrapping_add(buf[0]);
    if buf[16] != expected && buf[16] != expected_alt && buf[16] != expected_no_rid {
        return false;
    }
    if buf[6] > 100 {
        return false;
    }
    out.battery_percent = Some(buf[6]);
    out.power_state = if buf[7] != 0 {
        PowerState::Charging
    } else {
        PowerState::Discharging
    };
    out.voltage_mv = Some(u16::from_be_bytes([buf[8], buf[9]]));
    true
}

pub fn parse_sinowealth(buf: &[u8], out: &mut RawReading) -> bool {
    if buf.len() >= 4 && buf[0] == 0x03 && buf[1] == 0x00 && buf[2] <= 100 {
        out.battery_percent = Some(buf[2]);
        out.power_state = if buf[3] != 0 {
            PowerState::Charging
        } else {
            PowerState::Discharging
        };
        return true;
    }
    if buf.len() < 8 {
        return false;
    }
    for i in 5..buf.len().saturating_sub(2) {
        if buf[i] == 0x83
            && buf[i - 1] == 0x00
            && buf[i - 2] == 0x02
            && matches!(buf[i - 5], 0xA1 | 0xA2)
        {
            out.battery_percent = Some(buf[i + 2].min(100));
            out.power_state = if buf[i + 1] != 0 {
                PowerState::Charging
            } else {
                PowerState::Discharging
            };
            return true;
        }
    }
    false
}

pub fn parse_dualsense(buf: &[u8], out: &mut RawReading) -> bool {
    let b = if buf.first() == Some(&0x01) && buf.len() >= 54 {
        buf[53]
    } else if buf.first() == Some(&0x31) && buf.len() >= 55 {
        out.conn = ConnectionKind::BluetoothClassic;
        buf[54]
    } else {
        return false;
    };
    let lvl = b & 0x0F;
    let st = (b >> 4) & 0x0F;
    if st > 0x02 {
        return false;
    }
    let pct = if st == 0x02 { 100 } else { (lvl * 10 + 5).min(100) };
    out.battery_percent = Some(pct);
    out.is_estimated = true;
    out.power_state = match st {
        0x02 => PowerState::Full,
        0x01 => PowerState::Charging,
        _ => PowerState::Discharging,
    };
    true
}

pub fn parse_dualshock4(buf: &[u8], out: &mut RawReading) -> bool {
    let b = if buf.first() == Some(&0x01) && buf.len() >= 32 {
        if out.conn == ConnectionKind::Dongle24G && (buf[31] & 0x04) != 0 {
            out.asleep = true;
            return true;
        }
        buf[30]
    } else if buf.first() == Some(&0x11) && buf.len() >= 34 {
        out.conn = ConnectionKind::BluetoothClassic;
        buf[32]
    } else {
        return false;
    };
    let lvl = b & 0x0F;
    let cable = (b & 0x10) != 0;
    if cable {
        match lvl {
            0..=9 => {
                out.battery_percent = Some(lvl * 10 + 5);
                out.power_state = PowerState::Charging;
            }
            10 => {
                out.battery_percent = Some(100);
                out.power_state = PowerState::Charging;
            }
            11 => {
                out.battery_percent = Some(100);
                out.power_state = PowerState::Full;
            }
            _ => return false,
        }
    } else {
        if lvl > 10 {
            return false;
        }
        out.battery_percent = Some(if lvl < 10 { lvl * 10 + 5 } else { 100 });
        out.power_state = PowerState::Discharging;
    }
    out.is_estimated = true;
    true
}

fn query_out_and_parse<F>(
    dev: &HidHandle,
    req: &[u8],
    intr_first: bool,
    attempts: usize,
    read_ms: u32,
    min_len: usize,
    mut parse_fn: F,
) -> bool
where
    F: FnMut(&[u8]) -> bool,
{
    dev.drain_inputs(6);
    let wrote = if intr_first {
        dev.write_output_intr(req)
    } else {
        dev.write_output(req)
    };
    if !wrote {
        return false;
    }
    let mut resp = [0u8; 260];
    for _ in 0..attempts {
        let Some(n) = dev.read_input(&mut resp, read_ms) else {
            break;
        };
        if n >= min_len && parse_fn(&resp[..n]) {
            return true;
        }
    }
    false
}

pub fn variant_protocol_name(variant: ProtoVariant) -> &'static str {
    match variant {
        GameSirG7ProStream => "GameSir G7 Pro HID",
        GameSirCyclone2 => "GameSir HID (FFF0)",
        GameSirSuperNova => "GameSir Super Nova HID",
        GameSirNova2Lite => "GameSir Nova 2 Lite HID",
        FlydigiV1DInput | FlydigiV2Vendor => "Flydigi Vendor HID",
        BeitongKp40 | BeitongKp20Cipher => "Beitong Vendor HID",
        DualSense => "Sony DualSense HID",
        DualShock4 => "Sony DualShock 4 HID",
        SwitchPro => "Nintendo Switch Pro HID",
        EightBitDo => "8BitDo Vendor HID",
        Razer90Mouse | Razer90KbWireless | RazerBsV2_2020 | RazerPaHeadset => "Razer 90B/PA HID",
        Sinowealth65B | ArbiterAkitsu => "Sinowealth 65B",
        CompxOutput17B | CompxFeature17B => "Compx 17B",
        Endgame4KDongle => "Endgame 4K HID",
        Atk54L15 | Atk52840 | AtkMouseInfo | AtkHoltek | AtkEvision | AtkHfdKb => "ATK/VXE HID",
        RogDirect1207 | RogOmniMouse | RogOmniKb | RogKb1201 | RogAvneraHs => "ASUS ROG HID",
        CorsairBragi | CorsairVoidElite | CorsairLegacyNxp => "Corsair Bragi/HID",
        ViaRawHid => "VIA/QMK RawHID",
        MchoseBy20B => "Bytech/MCHOSE 20B",
        MchoseHid4D | MchoseQhwKb | MchoseM7 | MchoseG7 | MchoseV9Hs => "MCHOSE HID",
        RongyuanF7 => "RongYuan F7",
        _ => "Vendor HID",
    }
}

/// Executes a matched `ProtoEntry` against `info` (and composite `all` siblings when split-collection).
pub fn query_protocol_entry(
    e: &ProtoEntry,
    info: &HidInterfaceInfo,
    all: &[HidInterfaceInfo],
    passive_listen_ms: u32,
) -> Option<RawReading> {
    let mut out = RawReading::new(e.kind, e.conn, "vendor_hid");
    out.vid = info.vid;
    out.pid = info.pid;
    out.brand = e.brand.to_string();
    out.protocol_label = fmt_proto_id(variant_protocol_name(e.variant), info.vid, info.pid);
    out.name = {
        let prod = info.product.trim();
        let low = prod.to_ascii_lowercase();
        let is_generic = low.is_empty()
            || low == "usb input device"
            || low == "hid-compliant device"
            || low == "hid device"
            || low == "usb receiver";
        if !is_generic {
            prod.to_string()
        } else {
            e.name.to_string()
        }
    };
    out.stable_id = format!("hid:{:04x}:{:04x}:{}", info.vid, info.pid, info.group_key);

    match e.variant {
        GameSirG7ProStream => {
            if info.input_len < 34 {
                return None;
            }
            let dev = HidHandle::open(&info.path_wide, false, true)?;
            let is_wired = matches!(info.pid, 0x109B | 0x1003 | 0x105D);
            let mut resp = [0u8; 128];
            // Passive zero-write read first (never disturbs active XInput gameplay!).
            for _ in 0..6 {
                if let Some(n) = dev.read_input(&mut resp, 45)
                    && n >= 34
                    && parse_gamesir_g7_pro_frame(&resp[..n], is_wired, &mut out)
                {
                    out.source_tag = "gamesir_g7_pro";
                    out.stable_id = "gamesir:g7_pro".to_string();
                    return Some(out);
                }
            }
            None
        }

        GameSirCyclone2 => {
            let dev = HidHandle::open(&info.path_wide, true, true)?;
            if !dev.can_read {
                return None;
            }
            let parse_fff0 = |b: &[u8], out: &mut RawReading| -> bool {
                if b.len() >= 37 && b[0] == 0x12 && (b[1] | b[2] | b[3] | b[4]) != 0 && b[36] <= 100
                {
                    out.battery_percent = Some(b[36]);
                    out.power_state = match b[35] {
                        0 => PowerState::Discharging,
                        2 => PowerState::Full,
                        _ => PowerState::Charging,
                    };
                    true
                } else {
                    parse_gamesir_g7_pro_frame(b, false, out)
                }
            };

            let mut ok = false;
            let mut resp = [0u8; 64];
            // 1. Passive listen (3x35ms) catches unprompted Report 0x10 streams (G7 Pro).
            for _ in 0..3 {
                if let Some(n) = dev.read_input(&mut resp, 35)
                    && parse_fff0(&resp[..n], &mut out)
                {
                    ok = true;
                    break;
                }
            }

            // 2. Active vendor queries: GameSir G7 Pro BeginSession + Heartbeat (`PROTOCOL.md` / G7Bridge),
            //    followed by Cyclone 2 (`0F F2`, `0F 03`).
            if !ok && dev.output_len >= 6 {
                let olen = dev.output_len.min(64);
                let mut begin_pkt = [0u8; 64];
                begin_pkt[0] = 0x0F;
                begin_pkt[2] = 0x01;
                begin_pkt[3] = 0x01;
                begin_pkt[4] = 0xF2;
                if dev.write_output_intr(&begin_pkt[..olen]) {
                    unsafe {
                        Sleep(20);
                    }
                    let mut hb_pkt = [0u8; 64];
                    hb_pkt[0] = 0x0F;
                    hb_pkt[2] = 0x02;
                    hb_pkt[3] = 0x02;
                    hb_pkt[4] = 0xF2;
                    ok = query_out_and_parse(&dev, &hb_pkt[..olen], true, 8, 65, 34, |b| {
                        parse_fff0(b, &mut out)
                    });
                }
            }

            if !ok && dev.output_len >= 3 {
                let olen = dev.output_len.min(64);
                let cmds: [[u8; 4]; 3] = [
                    [0x0F, 0xF2, 0x00, 0x00],
                    [0x0F, 0x00, 0x01, 0x02],
                    [0x0F, 0x03, 0x00, 0x00],
                ];
                for cmd in cmds {
                    let mut req = [0u8; 64];
                    req[..4].copy_from_slice(&cmd);
                    ok = query_out_and_parse(&dev, &req[..olen], true, 6, 65, 34, |b| {
                        parse_fff0(b, &mut out)
                    });
                    if ok {
                        break;
                    }
                }
            }

            ok.then(|| {
                out.source_tag = "gamesir_c2";
                out.protocol_label = fmt_proto_id("GameSir HID (FFF0)", info.vid, info.pid);
                out
            })
        }

        GameSirSuperNova => {
            let dev = HidHandle::open(&info.path_wide, true, true)?;
            if dev.output_len < 32 || dev.input_len < 14 || !dev.can_read {
                return None;
            }
            if !dev.collect_output_rids().contains(&0x07) {
                return None;
            }
            let mut req = [0u8; 64];
            req[0] = 0x07;
            req[1] = 0x03;
            req[2] = 0x0A;
            req[3] = 0x01;
            let olen = dev.output_len.min(64);
            query_out_and_parse(&dev, &req[..olen], true, 8, 100, 14, |b| {
                if b[0] != 0x06 || b[2] != 0x0A || b[3] != 0x01 {
                    return false;
                }
                if b[13] == 0xFF {
                    out.power_state = PowerState::Charging;
                    return true;
                }
                if b[13] <= 100 && !(b[13] == 0 && b[4] == 0) {
                    out.battery_percent = Some(b[13]);
                    return true;
                }
                false
            })
            .then_some(out)
        }

        GameSirNova2Lite => {
            let dev = HidHandle::open(&info.path_wide, true, true)?;
            if dev.output_len < 3 || !dev.can_read {
                return None;
            }
            let mut req = [0u8; 65];
            req[0] = 0x00;
            req[1] = 0x01;
            req[2] = 0x01;
            let olen = dev.output_len.clamp(3, 65);
            query_out_and_parse(&dev, &req[..olen], true, 10, 100, 19, |b| {
                let d = if b[0] == 0x00 && b.len() >= 20 { &b[1..] } else { b };
                if d[0] != 0x01 || d.len() < 19 {
                    return false;
                }
                if d[18] == 0xFF {
                    out.power_state = PowerState::Charging;
                    return true;
                }
                if d[18] <= 100 {
                    out.battery_percent = Some(d[18]);
                    return true;
                }
                false
            })
            .then_some(out)
        }

        FlydigiV1DInput => {
            let dev = HidHandle::open(&info.path_wide, true, true)?;
            if dev.output_len < 12 || !dev.can_read {
                return None;
            }
            let mut req = [0u8; 64];
            req[0] = 0x05;
            req[1] = 0xEC;
            let olen = dev.output_len.min(64);
            query_out_and_parse(&dev, &req[..olen], true, 8, 90, 22, |b| {
                if b.len() >= 22 && b[15] == 0xEC && b[21] <= 100 {
                    out.battery_percent = Some(b[21]);
                    out.power_state = if b[20] == 1 {
                        PowerState::Charging
                    } else {
                        PowerState::Discharging
                    };
                    true
                } else {
                    false
                }
            })
            .then_some(out)
        }

        FlydigiV2Vendor => {
            let dev = HidHandle::open(&info.path_wide, true, true)?;
            if dev.output_len < 8 || !dev.can_read {
                return None;
            }
            let mut req = [0u8; 64];
            let off = usize::from(dev.output_len == 65);
            req[off] = 0x5A;
            req[off + 1] = 0xA5;
            req[off + 2] = 0x01;
            let olen = dev.output_len.min(64);
            query_out_and_parse(&dev, &req[..olen], true, 8, 90, 12, |b| {
                let d = if b[0] != 0x5A && b.len() >= 13 && b[1] == 0x5A { &b[1..] } else { b };
                if d.len() >= 10 && d[0] == 0x5A && d[1] == 0xA5 && d[9] <= 100 && d[9] > 0 {
                    out.battery_percent = Some(d[9]);
                    out.power_state = if d[8] == 1 {
                        PowerState::Charging
                    } else {
                        PowerState::Discharging
                    };
                    true
                } else {
                    false
                }
            })
            .then_some(out)
        }

        BeitongKp40 => {
            let dev = HidHandle::open(&info.path_wide, true, true)?;
            let mut req = [0u8; 64];
            req[0] = 0x02;
            req[1] = 0x15;
            let olen = dev.output_len.clamp(2, 64);
            query_out_and_parse(&dev, &req[..olen], true, 6, 100, 5, |b| {
                if b[0] == 0x02 && b[1] == 0x15 && b[2] <= 100 && b[2] > 0 {
                    out.battery_percent = Some(b[2]);
                    out.power_state = if b[4] == 1 {
                        PowerState::Charging
                    } else {
                        PowerState::Discharging
                    };
                    true
                } else {
                    false
                }
            })
            .then_some(out)
        }

        BeitongKp20Cipher => {
            let dev = HidHandle::open(&info.path_wide, true, true)?;
            let mut req = [0u8; 64];
            req[0] = 0x02;
            req[1] = beitong_kp20_enc(0x15);
            let olen = dev.output_len.clamp(2, 64);
            query_out_and_parse(&dev, &req[..olen], true, 6, 100, 5, |b| {
                if b[0] == 0x02 && beitong_kp20_dec(b[1]) == 0x15 {
                    let lvl = beitong_kp20_dec(b[2]);
                    if lvl <= 100 {
                        out.battery_percent = Some(lvl);
                        out.power_state = if beitong_kp20_dec(b[4]) == 1 {
                            PowerState::Charging
                        } else {
                            PowerState::Discharging
                        };
                        return true;
                    }
                }
                false
            })
            .then_some(out)
        }

        DualSense => {
            let dev = HidHandle::open(&info.path_wide, false, true)?;
            if info.is_bluetooth && dev.feature_len > 0 {
                let mut fbuf = [0u8; 128];
                let _ = dev.get_feature(0x05, &mut fbuf[..dev.feature_len.min(128)]);
            }
            let mut resp = [0u8; 128];
            for _ in 0..4 {
                if let Some(n) = dev.read_input(&mut resp, passive_listen_ms.min(180))
                    && n >= 54
                    && parse_dualsense(&resp[..n], &mut out)
                {
                    return Some(out);
                }
            }
            None
        }

        DualShock4 => {
            let dev = HidHandle::open(&info.path_wide, false, true)?;
            if info.is_bluetooth && dev.feature_len > 0 {
                let mut fbuf = [0u8; 128];
                let _ = dev.get_feature(0x05, &mut fbuf[..dev.feature_len.min(128)]);
            }
            let mut resp = [0u8; 128];
            for _ in 0..4 {
                if let Some(n) = dev.read_input(&mut resp, passive_listen_ms.min(180))
                    && n >= 32
                    && parse_dualshock4(&resp[..n], &mut out)
                {
                    return Some(out);
                }
            }
            None
        }

        SwitchPro | EightBitDo | Steam2025 | AmazonLuna | SInput | BekenPush | SonyPulse3D => {
            let dev = HidHandle::open(&info.path_wide, false, true)?;
            let mut resp = [0u8; 128];
            for _ in 0..4 {
                let Some(n) = dev.read_input(&mut resp, passive_listen_ms.min(220)) else {
                    break;
                };
                if n < 2 {
                    continue;
                }
                let b = &resp[..n];
                let matched = match e.variant {
                    SwitchPro if n >= 3 && b[0] == 0x30 => {
                        let hi = (b[2] >> 4) & 0x0F;
                        out.battery_percent = Some(((hi >> 1) * 25).min(100));
                        out.is_estimated = true;
                        out.power_state = if (hi & 1) != 0 {
                            PowerState::Charging
                        } else {
                            PowerState::Discharging
                        };
                        true
                    }
                    EightBitDo if n >= 15 && matches!(b[0], 0x01 | 0x04) && (b[14] & 0x7F) <= 100 => {
                        out.battery_percent = Some(b[14] & 0x7F);
                        out.power_state = if (b[14] & 0x80) != 0 {
                            PowerState::Charging
                        } else {
                            PowerState::Discharging
                        };
                        true
                    }
                    Steam2025 if n >= 3 && b[0] == 0x43 && b[2] <= 100 => {
                        out.battery_percent = Some(b[2]);
                        out.power_state = match b[1] {
                            4 => PowerState::Full,
                            2 => PowerState::Charging,
                            _ => PowerState::Discharging,
                        };
                        true
                    }
                    AmazonLuna if b[0] == 0x04 && b[1] > 0 => {
                        out.battery_percent = Some(round_div(b[1] as u32 * 100, 255));
                        true
                    }
                    SInput if n >= 3 && b[0] == 0x01 && matches!(b[1], 2..=4) => {
                        if b[1] == 3 {
                            out.battery_percent = Some(100);
                            out.power_state = PowerState::Full;
                            true
                        } else if (1..=100).contains(&b[2]) {
                            out.battery_percent = Some(b[2]);
                            out.power_state = if b[1] == 2 {
                                PowerState::Charging
                            } else {
                                PowerState::Discharging
                            };
                            true
                        } else {
                            false
                        }
                    }
                    BekenPush if n >= 5 && b[0] == 0x03 && b[2] == 0x40 => {
                        let lvl = b[4] & 0x7F;
                        if (1..=100).contains(&lvl) {
                            out.battery_percent = Some(if lvl <= 10 { lvl * 10 } else { lvl });
                            out.power_state = if (b[4] & 0x80) != 0 || b[3] == 1 {
                                PowerState::Charging
                            } else {
                                PowerState::Discharging
                            };
                            true
                        } else {
                            false
                        }
                    }
                    SonyPulse3D if n >= 4 && b[0] == 0xB0 && (b[2] & 0x7F) <= 100 => {
                        out.battery_percent = Some(b[2] & 0x7F);
                        out.power_state = if (b[2] & 0x80) != 0 {
                            PowerState::Charging
                        } else {
                            PowerState::Discharging
                        };
                        true
                    }
                    _ => false,
                };
                if matched {
                    return Some(out);
                }
            }
            None
        }

        NvidiaShield => {
            let dev = HidHandle::open(&info.path_wide, true, true)?;
            let mut req = [0u8; 64];
            req[0] = 0x04;
            req[1] = 0x03;
            let olen = dev.output_len.clamp(2, 64);
            query_out_and_parse(&dev, &req[..olen], true, 5, 100, 6, |b| {
                if b.len() >= 6 && b[0] == 0x03 && b[5] <= 100 {
                    out.battery_percent = Some(b[5]);
                    out.power_state = if b[4] == 1 {
                        PowerState::Charging
                    } else {
                        PowerState::Discharging
                    };
                    true
                } else {
                    false
                }
            })
            .then_some(out)
        }

        Razer90Mouse | Razer90KbWireless => {
            if info.feature_len < 90 {
                return None;
            }
            let dev = HidHandle::open(&info.path_wide, false, false)?;
            let tx_ids: &[u8] = if e.variant == Razer90KbWireless {
                &[0x9F, 0x1F, 0xFF]
            } else {
                &[0x1F, 0x3F, 0xFF]
            };
            let mut rbuf = [0u8; 92];
            let flen = dev.feature_len.clamp(90, 91);
            for &tx in tx_ids {
                let req_lvl = build_razer90(tx, 0x80);
                if !dev.set_feature(&req_lvl[..flen]) {
                    continue;
                }
                for wait in [30u32, 45, 65] {
                    unsafe {
                        Sleep(wait);
                    }
                    if dev.get_feature(0x00, &mut rbuf[..flen])
                        && let Some((st, raw_lvl)) = parse_razer90(&rbuf[..flen], 0x80)
                        && st == 0x02
                        && raw_lvl > 0
                    {
                        out.battery_percent = Some(round_div(raw_lvl as u32 * 100, 255));
                        let req_chg = build_razer90(tx, 0x81);
                        if dev.set_feature(&req_chg[..flen]) {
                            unsafe {
                                Sleep(30);
                            }
                            if dev.get_feature(0x00, &mut rbuf[..flen])
                                && let Some((0x02, chg)) = parse_razer90(&rbuf[..flen], 0x81)
                                && chg != 0
                            {
                                out.power_state = PowerState::Charging;
                            }
                        }
                        out.source_tag = "razer90";
                        return Some(out);
                    }
                }
            }
            None
        }

        RazerBsV2_2020 => {
            if info.feature_len < 15 {
                return None;
            }
            let dev = HidHandle::open(&info.path_wide, false, false)?;
            let mut rbuf = [0u8; 65];
            let flen = dev.feature_len.min(65);
            if !dev.get_feature(0xFF, &mut rbuf[..flen]) {
                return None;
            }
            let prefix = [0xFF, 0x0F, 0x05, 0xFE, 0x12, 0x04, 0x1F, 0x08, 0x05];
            if rbuf[..9] != prefix || rbuf[14] > 100 {
                return None;
            }
            out.battery_percent = Some(rbuf[14]);
            out.power_state = match rbuf[11] {
                0x06 => PowerState::Full,
                0x09 => PowerState::Charging,
                _ => PowerState::Discharging,
            };
            Some(out)
        }

        RazerPaHeadset => {
            let dev = HidHandle::open(&info.path_wide, true, true)?;
            if dev.output_len < 16 || !dev.can_read {
                return None;
            }
            let mut req = [0u8; 64];
            req[0] = 0x02;
            req[1] = 0x80;
            req[2] = 0x08;
            req[5] = b'P';
            req[6] = b'A';
            req[7] = 0x08;
            req[9] = 0x01;
            req[10] = 0x09; // battery
            let olen = dev.output_len.min(64);
            query_out_and_parse(&dev, &req[..olen], false, 6, 120, 16, |b| {
                for c in [12usize, 11usize] {
                    if c + 3 < b.len() && b[c] == 0x09 && b[c + 1] == 0x01 && b[c + 3] <= 100 && b[c + 3] > 0 {
                        out.battery_percent = Some(b[c + 3]);
                        return true;
                    }
                }
                false
            })
            .then_some(out)
        }

        Sinowealth65B | ArbiterAkitsu => {
            if info.feature_len < 64 {
                return None;
            }
            let dev = HidHandle::open(&info.path_wide, true, false)?;
            let mut req = [0u8; 65];
            req[3] = 0x02;
            req[4] = 0x02;
            req[6] = 0x83;
            let flen = dev.feature_len.min(65);
            for _ in 0..2 {
                if !dev.set_feature(&req[..flen]) {
                    break;
                }
                for wait in [70u32, 50] {
                    unsafe {
                        Sleep(wait);
                    }
                    let mut rbuf = [0u8; 65];
                    if dev.get_feature(0x00, &mut rbuf[..flen])
                        && parse_sinowealth(&rbuf[..flen], &mut out)
                    {
                        if e.variant == ArbiterAkitsu && e.conn == R24 && out.battery_percent == Some(0) {
                            return None;
                        }
                        return Some(out);
                    }
                }
            }
            None
        }

        Endgame4KDongle => {
            if info.feature_len < 64 {
                return None;
            }
            let dev = HidHandle::open(&info.path_wide, true, false)?;
            let flen = dev.feature_len.min(65);
            let mut req = [0u8; 65];
            req[0] = 0xA1;
            req[1] = 0xB4;
            if !dev.set_feature(&req[..flen]) {
                return None;
            }
            for attempt in 0..3u32 {
                unsafe {
                    Sleep(140 + attempt * 80);
                }
                let mut rbuf = [0u8; 65];
                if dev.get_feature(0xA1, &mut rbuf[..flen]) && rbuf[0] == 0xA1 {
                    if rbuf[1] == 0x03 {
                        continue; // busy
                    }
                    if rbuf[1] == 0x01 && rbuf[16] <= 100 {
                        out.battery_percent = Some(rbuf[16]);
                        // Optional read-only 0x0E model query
                        req[1] = 0x0E;
                        if dev.set_feature(&req[..flen]) {
                            unsafe {
                                Sleep(120);
                            }
                            if dev.get_feature(0xA1, &mut rbuf[..flen])
                                && rbuf[1] == 0x01
                                && rbuf[16] == 0x67
                                && rbuf[17] == 0x33
                            {
                                let mpid = u16::from_le_bytes([rbuf[18], rbuf[19]]);
                                out.name = match mpid {
                                    0x1972 => "Endgame Gear OP1w 4k",
                                    0x1984 => "Endgame Gear OP1w 4k v2",
                                    0x1968 => "Endgame Gear XM2w 4k",
                                    0x1982 => "Endgame Gear XM2w 4k v2",
                                    _ => e.name,
                                }
                                .to_string();
                            }
                        }
                        return Some(out);
                    }
                    if matches!(rbuf[1], 0x08 | 0x11) {
                        out.asleep = true;
                        return Some(out);
                    }
                    break;
                }
            }
            None
        }

        CompxOutput17B => {
            let dev = HidHandle::open(&info.path_wide, true, true)?;
            if dev.output_len < 17 || !dev.can_read {
                return None;
            }
            let req = build_compx(0x04);
            query_out_and_parse(&dev, &req, info.usage_page == 0xFF04, 6, 80, 17, |b| {
                parse_compx(b, &mut out)
            })
            .then_some(out)
        }

        CompxFeature17B => {
            if info.is_system_exclusive || info.feature_len != 17 {
                return None;
            }
            let cmd_dev = HidHandle::open(&info.path_wide, false, true)?;
            let req = build_compx(0x04);
            // Support split Feature-command + sibling Input-notify collections (Dareu A950/A955, AJ199)
            let notify_dev = if cmd_dev.can_read && cmd_dev.input_len >= 17 {
                None
            } else {
                all.iter()
                    .find(|s| {
                        s.group_key == info.group_key
                            && s.path != info.path
                            && !s.is_system_exclusive
                            && s.input_len >= 17
                    })
                    .and_then(|s| HidHandle::open(&s.path_wide, false, true))
            };
            let reader = notify_dev.as_ref().unwrap_or(&cmd_dev);
            reader.drain_inputs(4);
            if !cmd_dev.set_feature(&req) {
                return None;
            }
            unsafe {
                Sleep(30);
            }
            let mut fbuf = [0u8; 17];
            if cmd_dev.get_feature(0x08, &mut fbuf) && parse_compx(&fbuf, &mut out) {
                return Some(out);
            }
            if reader.can_read {
                let mut ibuf = [0u8; 32];
                for _ in 0..4 {
                    if let Some(n) = reader.read_input(&mut ibuf, 70)
                        && n >= 17
                        && parse_compx(&ibuf[..n], &mut out)
                    {
                        return Some(out);
                    }
                }
            }
            None
        }

        Atk54L15 | Atk52840 | AtkMouseInfo | AtkHoltek | AtkEvision | AtkHfdKb | VgnKing | VgnLdms
        | VgnZhou | VgnSirenV2 => query_atk_vgn_family(e, info, &mut out),

        RogDirect1207 | RogOmniMouse | RogOmniKb | RogKb1201 | RogAvneraHs => {
            query_asus_rog_family(e, info, all, &mut out)
        }

        CorsairBragi | CorsairVoidElite | CorsairLegacyNxp => {
            query_corsair_family(e, info, &mut out)
        }

        SsRival3 | SsAerox | SsApexPro | SsNova7 | SsNova5 | SsArctis7Plus | SsNovaPro
        | SsNovaElite | SsArctis1 | SsArctis7 | SsArctis9 | SsGameBuds => {
            query_steelseries_family(e, info, &mut out)
        }

        HxGen1 | HxKingston | HxGen2 | HxHaste2 | HxCloud3S | HxAlpha2 | HxAlphaWireless
        | HxFlight | HxAiroha => query_hyperx_family(e, info, &mut out),

        RapooMouseR7 | RapooGen1Ba | RapooVisionAp | RapooKbBd => {
            query_rapoo_family(e, info, passive_listen_ms, &mut out)
        }

        ZowieEcCw | ZowieDwSplit | VaxeeF0E | FinalmouseUlx | NinjutsoV2Sprime | NinjutsoV3 => {
            query_esports_mice(e, info, all, &mut out)
        }

        _ => query_extended_families(e, info, &mut out),
    }
    .map(|mut r| {
        if e.pid == 0xFFFF
            && matches!(r.kind, DeviceKind::Mouse | DeviceKind::Keyboard)
            && let Some(inferred) = infer_kind_from_group(info, all)
        {
            r.kind = inferred;
        }
        r
    })
}

fn query_atk_vgn_family(
    e: &ProtoEntry,
    info: &HidInterfaceInfo,
    out: &mut RawReading,
) -> Option<RawReading> {
    match e.variant {
        AtkHoltek => {
            if info.feature_len < 10 {
                return None;
            }
            let dev = HidHandle::open(&info.path_wide, true, false)?;
            let mut r = [0u8; 32];
            let flen = dev.feature_len.min(32);
            if !dev.get_feature(0x00, &mut r[..flen]) {
                return None;
            }
            let d = if r[0] == 0 && flen >= 11 && r[1] == 0x82 { &r[1..] } else { &r[..] };
            if d[0] != 0x82 {
                return None;
            }
            if d[9] == 0 {
                out.asleep = true;
                return Some(out.clone());
            }
            let pct = d[8] & 0x7F;
            if (1..=100).contains(&pct) {
                out.battery_percent = Some(pct);
                out.power_state = if (d[8] & 0x80) != 0 {
                    PowerState::Charging
                } else {
                    PowerState::Discharging
                };
                return Some(out.clone());
            }
            None
        }
        Atk54L15 => {
            let dev = HidHandle::open(&info.path_wide, true, true)?;
            let mut req = [0u8; 64];
            req[..8].copy_from_slice(&[0x08, 0x7D, 0x72, 0x02, 0x00, 0x01, 0x07, 0x01]);
            let olen = dev.output_len.clamp(8, 64);
            query_out_and_parse(&dev, &req[..olen], false, 6, 80, 8, |b| {
                let d = if b[0] == 0 && b.len() >= 9 && b[2] == 0x72 { &b[1..] } else { b };
                if d.len() >= 8 && d[1] == 0x72 && d[5] == 0x07 && d[7] <= 100 {
                    out.battery_percent = Some(d[7]);
                    true
                } else {
                    false
                }
            })
            .then(|| out.clone())
        }
        Atk52840 => {
            let dev = HidHandle::open(&info.path_wide, true, true)?;
            let req = build_compx(0x04);
            query_out_and_parse(&dev, &req, false, 6, 80, 8, |b| {
                if b[0] == 0x08 && b[1] == 0x04 && b[6] <= 100 {
                    out.battery_percent = Some(b[6]);
                    out.power_state = if b[7] != 0 {
                        PowerState::Charging
                    } else {
                        PowerState::Discharging
                    };
                    true
                } else {
                    false
                }
            })
            .then(|| out.clone())
        }
        AtkMouseInfo => {
            let dev = HidHandle::open(&info.path_wide, true, true)?;
            let rid = if info.usage_page == 0xFF88 { 0x08 } else { 0x0B };
            let mut req = [0u8; 64];
            req[0] = rid;
            req[1] = 0x13;
            let olen = dev.output_len.clamp(8, 64);
            query_out_and_parse(&dev, &req[..olen], true, 6, 90, 20, |b| {
                let r = if b[0] != 0x13 && b.len() >= 21 && b[1] == 0x13 { &b[1..] } else { b };
                if r.len() >= 20 && r[0] == 0x13 && r[2] == 0 && r[17] <= 100 && r[17] > 0 {
                    out.battery_percent = Some(r[17]);
                    out.power_state = if r[18] == 1 {
                        PowerState::Full
                    } else if r[16] == 1 {
                        PowerState::Charging
                    } else {
                        PowerState::Discharging
                    };
                    true
                } else {
                    false
                }
            })
            .then(|| out.clone())
        }
        AtkEvision => {
            let dev = HidHandle::open(&info.path_wide, true, true)?;
            let rid = if info.usage_page == 0xFFB2 { 0x05 } else { 0x04 };
            let mut req = [0u8; 64];
            req[0] = rid;
            req[3] = 0x1A;
            req[4] = 0x06;
            req[1] = 0x20; // checksum 0x1A + 0x06
            let olen = dev.output_len.clamp(32, 64);
            query_out_and_parse(&dev, &req[..olen], true, 6, 90, 10, |b| {
                let p = if matches!(b[0], 0x04 | 0x05) { &b[1..] } else { b };
                if p.len() >= 9 && p[2] == 0x1A && (1..=100).contains(&p[7]) {
                    out.battery_percent = Some(p[7]);
                    out.power_state = if p[8] != 0 {
                        PowerState::Charging
                    } else {
                        PowerState::Discharging
                    };
                    true
                } else {
                    false
                }
            })
            .then(|| out.clone())
        }
        AtkHfdKb => {
            let dev = HidHandle::open(&info.path_wide, true, true)?;
            let mut req = [0u8; 65];
            req[0] = 0x00;
            req[1] = 0x02;
            req[2] = 0x96;
            req[3] = 0x24;
            let olen = dev.output_len.clamp(32, 65);
            query_out_and_parse(&dev, &req[..olen], true, 5, 80, 8, |b| {
                let d = if b[0] == 0 && b.len() >= 9 { &b[1..] } else { b };
                if d.len() >= 7 && d[0] == 0x02 && d[1] == 0x96 && (1..=100).contains(&d[5]) {
                    out.battery_percent = Some(d[5]);
                    out.power_state = if d[6] != 0 {
                        PowerState::Charging
                    } else {
                        PowerState::Discharging
                    };
                    true
                } else {
                    false
                }
            })
            .then(|| out.clone())
        }
        VgnKing => {
            let dev = HidHandle::open(&info.path_wide, true, true)?;
            let mut req = [0u8; 64];
            req[0] = 0x20;
            req[8] = 0x08;
            req[9] = 0x04;
            let olen = dev.output_len.clamp(24, 64);
            query_out_and_parse(&dev, &req[..olen], true, 6, 80, 18, |b| {
                let d = if b[0] == 0x20 && b.len() >= 18 { &b[1..] } else { b };
                if d.len() >= 17 && d[7] == 0x08 && (1..=100).contains(&d[16]) {
                    out.battery_percent = Some(d[16]);
                    out.power_state = if (d[15] & 0x02) == 0 {
                        PowerState::Charging
                    } else {
                        PowerState::Discharging
                    };
                    true
                } else {
                    false
                }
            })
            .then(|| out.clone())
        }
        VgnLdms => {
            let dev = HidHandle::open(&info.path_wide, true, true)?;
            let mut req = [0u8; 64];
            req[0] = 0xA0;
            req[1] = 0x02;
            req[2] = 0x25;
            let olen = dev.output_len.clamp(8, 64);
            query_out_and_parse(&dev, &req[..olen], true, 5, 80, 4, |b| {
                let d = if b[0] == 0xA0 && b.len() >= 4 { &b[1..] } else { b };
                if d.len() >= 3 && d[0] == 0x02 && d[1] == 0x25 && (1..=100).contains(&d[2]) {
                    out.battery_percent = Some(d[2]);
                    true
                } else {
                    false
                }
            })
            .then(|| out.clone())
        }
        VgnZhou => {
            let dev = HidHandle::open(&info.path_wide, true, true)?;
            let mut req = [0u8; 64];
            req[0] = 0x55;
            req[1] = 0x65;
            req[2] = 0x01;
            let olen = dev.output_len.clamp(4, 64);
            query_out_and_parse(&dev, &req[..olen], true, 5, 90, 3, |b| {
                let d = if matches!(b[0], 0x55 | 0x00) && b.len() >= 3 && b[1] == 0x65 { &b[1..] } else { b };
                if d.len() >= 2 && d[0] == 0x65 && (1..=100).contains(&d[1]) {
                    out.battery_percent = Some(d[1]);
                    true
                } else {
                    false
                }
            })
            .then(|| out.clone())
        }
        VgnSirenV2 => {
            let dev = HidHandle::open(&info.path_wide, true, true)?;
            let mut req = [0u8; 64];
            req[0] = 0x02;
            req[1] = 0x0B;
            req[2] = 0x01;
            let olen = dev.output_len.clamp(4, 64);
            query_out_and_parse(&dev, &req[..olen], true, 5, 90, 5, |b| {
                let d = if b[0] == 0x02 && b.len() >= 5 && b[1] == 0x0B { &b[1..] } else { b };
                if d.len() >= 4 && d[0] == 0x0B && d[1] == 0x01 && d[3] <= 9 {
                    out.battery_percent = Some((d[3] + 1) * 10);
                    out.is_estimated = true;
                    true
                } else {
                    false
                }
            })
            .then(|| out.clone())
        }
        _ => None,
    }
}

fn query_asus_rog_family(
    e: &ProtoEntry,
    info: &HidInterfaceInfo,
    all: &[HidInterfaceInfo],
    out: &mut RawReading,
) -> Option<RawReading> {
    if e.variant == RogAvneraHs {
        if info.feature_len < 16 {
            return None;
        }
        let dev = HidHandle::open(&info.path_wide, false, false)?;
        let mut r = [0u8; 64];
        let flen = dev.feature_len.min(64);
        if !dev.get_feature(0xFF, &mut r[..flen]) {
            return None;
        }
        let mv = u16::from_be_bytes([r[4], r[5]]);
        let pct = mv_to_percent(mv, CurveId::Solaar13Pt)?;
        out.voltage_mv = Some(mv);
        out.battery_percent = Some(pct);
        out.is_estimated = true;
        return Some(out.clone());
    }

    let dev = HidHandle::open(&info.path_wide, true, true)?;
    if dev.output_len < 10 || !dev.can_read {
        return None;
    }
    let mut req = [0u8; 65];
    let (rid, cmd1, cmd2) = match e.variant {
        RogOmniMouse => (0x03, 0x12, 0x07),
        RogOmniKb => (0x02, 0x12, 0x01),
        RogKb1201 => (0x00, 0x12, 0x01),
        _ => (0x00, 0x12, 0x07),
    };
    req[0] = rid;
    req[1] = cmd1;
    req[2] = cmd2;
    let olen = dev.output_len.min(65);
    let ok = query_out_and_parse(&dev, &req[..olen], true, 6, 100, 10, |b| {
        if cmd2 == 0x01 {
            let p = if b[0] == 0x12 && b[1] == 0x01 {
                b
            } else if b.len() >= 11 && b[1] == 0x12 && b[2] == 0x01 {
                &b[1..]
            } else {
                return false;
            };
            if p.len() < 9 || (p[0] == 0xFF && p[1] == 0xAA) {
                return false;
            }
            let mut pct = p[5];
            let chg = p[8];
            if p.len() >= 11 && p[5] <= 10 && p[10] <= 100 && p[10] > 10 {
                pct = p[10];
            }
            if pct > 100 || (pct == 0 && chg == 0) {
                return false;
            }
            out.battery_percent = Some(pct);
            out.power_state = if chg == 1 {
                if pct >= 100 {
                    PowerState::Full
                } else {
                    PowerState::Charging
                }
            } else {
                PowerState::Discharging
            };
            true
        } else {
            let (prefixed, p) = if b[0] == 0x12 && b[1] == 0x07 {
                (false, b)
            } else if b.len() >= 13 && matches!(b[0], 0x00 | 0x03) && b[1] == 0x12 && b[2] == 0x07 {
                (true, &b[1..])
            } else {
                return false;
            };
            if p.len() < 11 || (p[4] == 0xFF && p[5] == 0xAA) {
                return false;
            }
            let pct = if prefixed { b[5] } else { p[4] };
            let chg = if prefixed { b[10] } else { p[9] };
            if pct == 0 && chg == 0 {
                return false;
            }
            out.battery_percent = Some(if pct <= 4 && chg == 0 { pct * 25 } else { pct.min(100) });
            out.power_state = if chg != 0 {
                PowerState::Charging
            } else {
                PowerState::Discharging
            };
            true
        }
    });

    if !ok {
        return None;
    }

    // Resolve paired model name on ROG OMNI receiver (0B05:1ACE)
    if info.vid == 0x0B05
        && info.pid == 0x1ACE
        && let Some(pair_if) = all.iter().find(|s| {
            s.vid == 0x0B05
                && s.pid == 0x1ACE
                && s.group_key == info.group_key
                && s.usage_page == 0xFF02
        })
        && let Some(pdev) = HidHandle::open(&pair_if.path_wide, true, true)
    {
        let mut preq = [0u8; 65];
        preq[0] = 0x01;
        preq[1] = 0xA0;
        let polen = pdev.output_len.clamp(8, 65);
        let _ = query_out_and_parse(&pdev, &preq[..polen], true, 3, 100, 7, |b| {
            let p = if b[0] == 0x01 && b[1] == 0xA0 { &b[1..] } else { b };
            if p[0] != 0xA0 {
                return false;
            }
            let mut off = 4usize;
            while off + 2 <= p.len() {
                let mpid = u16::from_le_bytes([p[off], p[off + 1]]);
                if mpid == 0 {
                    break;
                }
                let matched_name = match (mpid, out.kind) {
                    (0x1B65, Mouse) => Some("ROG Harpe Ace Mini"),
                    (0x1A94, Mouse) => Some("ROG Harpe Ace Aim Lab"),
                    (0x1B68 | 0x1B69, Mouse) => Some("ROG Harpe Ace Extreme"),
                    (0x1B18 | 0x1B1A, Mouse) => Some("ROG Keris II Ace"),
                    (0x1C0E | 0x1D4E, Mouse) => Some("ROG Keris II Origin"),
                    (0x1A72, Mouse) => Some("ROG Gladius III Aimpoint"),
                    (0x1A85, Keyboard) => Some("ROG Azoth"),
                    (0x1B42, Keyboard) => Some("ROG Azoth Extreme"),
                    (0x1AB0, Keyboard) => Some("ROG Strix Scope II 96"),
                    (0x1B06, Keyboard) => Some("ROG Falchion RX"),
                    _ => None,
                };
                if let Some(nm) = matched_name {
                    out.name = nm.to_string();
                    return true;
                }
                off += 4;
            }
            false
        });
    }

    // Separate stable_id per OMNI slot (mouse vs keyboard)
    if info.pid == 0x1ACE {
        out.stable_id = format!("rog_omni:{}:{}", device_kind_name(out.kind), info.group_key);
    }
    Some(out.clone())
}

fn query_corsair_family(
    e: &ProtoEntry,
    info: &HidInterfaceInfo,
    out: &mut RawReading,
) -> Option<RawReading> {
    let dev = HidHandle::open(&info.path_wide, true, true)?;
    if dev.output_len < 16 || !dev.can_read {
        return None;
    }
    let olen = dev.output_len.min(65);
    match e.variant {
        CorsairBragi => {
            let targets: &[u8] = if out.kind == Headset { &[0x09, 0x08] } else { &[0x09, 0x08] };
            for &tgt in targets {
                let mut req = [0u8; 65];
                let off = usize::from(olen == 65);
                req[off] = 0x02;
                req[off + 1] = tgt;
                req[off + 2] = 0x02;
                req[off + 3] = 0x0F; // battery level (0..1000 = 0.0..100.0%)
                let mut raw_lvl: Option<u16> = None;
                if query_out_and_parse(&dev, &req[..olen], true, 5, 90, 5, |b| {
                    let d = if b[0] == 0 && b.len() >= 6 && b[1] == 0x01 { &b[1..] } else { b };
                    if d[0] != 0x01 {
                        return false;
                    }
                    if d[1] == 0x02 && d[2] == 0x00 {
                        raw_lvl = Some(u16::from_le_bytes([d[3], d[4]]));
                        return true;
                    }
                    if d.len() >= 6 && d[2] == 0x02 && d[3] == 0x00 {
                        raw_lvl = Some(u16::from_le_bytes([d[4], d[5]]));
                        return true;
                    }
                    false
                }) && let Some(v) = raw_lvl
                    && (1..=1000).contains(&v)
                {
                    out.battery_percent = Some(round_div(v as u32, 10));
                    req[off + 3] = 0x10; // charging status
                    let _ = query_out_and_parse(&dev, &req[..olen], true, 3, 70, 5, |b| {
                        let d = if b[0] == 0 && b.len() >= 6 && b[1] == 0x01 { &b[1..] } else { b };
                        let st = if d[0] == 0x01 && d[1] == 0x02 && d[2] == 0x00 {
                            Some(d[3])
                        } else if d.len() >= 6 && d[0] == 0x01 && d[2] == 0x02 && d[3] == 0x00 {
                            Some(d[4])
                        } else {
                            None
                        };
                        if let Some(cs) = st {
                            out.power_state = match cs {
                                2 => PowerState::Full,
                                1 => PowerState::Charging,
                                _ => PowerState::Discharging,
                            };
                            true
                        } else {
                            false
                        }
                    });
                    return Some(out.clone());
                }
            }
            None
        }
        CorsairVoidElite => {
            let mut req = [0u8; 65];
            req[0] = 0xC9;
            req[1] = 0x64;
            query_out_and_parse(&dev, &req[..olen], false, 5, 90, 5, |b| {
                let d = if b[0] == 0 && b.len() >= 6 && b[1] == 0x64 { &b[1..] } else { b };
                if d.len() >= 5 && d[0] == 0x64 && d[3] == 0xB1 && d[4] != 0 && (d[2] & 0x7F) <= 100 {
                    out.battery_percent = Some(d[2] & 0x7F);
                    out.power_state = if matches!(d[4], 4 | 5) {
                        PowerState::Charging
                    } else {
                        PowerState::Discharging
                    };
                    true
                } else {
                    false
                }
            })
            .then(|| out.clone())
        }
        CorsairLegacyNxp => {
            let mut req = [0u8; 65];
            req[0] = 0x0E;
            req[1] = 0x50;
            query_out_and_parse(&dev, &req[..olen], true, 5, 90, 7, |b| {
                let p = if b[0] == 0x0E && b.len() >= 8 { &b[1..] } else { b };
                let pct = match p.get(4).copied().unwrap_or(0) {
                    2 => 100,
                    3 => 90,
                    4 => 60,
                    5 => 30,
                    6 => 5,
                    7 => 10,
                    _ => return false,
                };
                out.battery_percent = Some(pct);
                out.is_estimated = true;
                out.power_state = if p[4] == 2 {
                    PowerState::Full
                } else if matches!(p[5], 2 | 3) {
                    PowerState::Charging
                } else {
                    PowerState::Discharging
                };
                true
            })
            .then(|| out.clone())
        }
        _ => None,
    }
}

fn query_steelseries_family(
    e: &ProtoEntry,
    info: &HidInterfaceInfo,
    out: &mut RawReading,
) -> Option<RawReading> {
    let dev = HidHandle::open(&info.path_wide, true, true)?;
    if dev.output_len < 4 || !dev.can_read {
        return None;
    }
    let olen = dev.output_len.min(65);
    let mut req = [0u8; 65];
    match e.variant {
        SsRival3 | SsArctis9 => {
            req[0] = 0x00;
            req[1] = 0xAA;
            if e.variant == SsArctis9 {
                req[2] = 0x01;
            }
        }
        SsAerox | SsApexPro => {
            req[0] = 0x00;
            req[1] = 0xD2;
        }
        SsNova7 | SsNova5 | SsArctis7Plus | SsGameBuds => {
            req[0] = 0x00;
            req[1] = 0xB0;
        }
        SsNovaPro | SsArctis1 | SsArctis7 => {
            req[0] = 0x06;
            req[1] = if e.variant == SsArctis7 { 0x18 } else { 0xB0 };
        }
        SsNovaElite => {
            req[0] = 0x01;
            req[1] = 0xB0;
        }
        _ => return None,
    }

    query_out_and_parse(&dev, &req[..olen], false, 5, 90, 2, |b| match e.variant {
        SsRival3 => {
            let d = if b[0] == 0 && b.len() >= 5 && b[1] == 0xAA { &b[1..] } else { b };
            if d.len() >= 4 && d[0] == 0xAA && d[1] <= 100 {
                out.battery_percent = Some(d[1]);
                out.power_state = if d[3] != 0 {
                    PowerState::Charging
                } else {
                    PowerState::Discharging
                };
                true
            } else {
                false
            }
        }
        SsAerox | SsApexPro => {
            let d = if b[0] == 0 && b.len() >= 3 && b[1] == 0xD2 { &b[1..] } else { b };
            if d.len() >= 2 && d[0] == 0xD2 {
                let chg = (d[1] & 0x80) != 0;
                let v = d[1] & 0x7F;
                let pct = if (1..=21).contains(&v) {
                    out.is_estimated = true;
                    (v - 1) * 5
                } else if v <= 100 {
                    v
                } else {
                    return false;
                };
                out.battery_percent = Some(pct);
                out.power_state = if chg {
                    PowerState::Charging
                } else {
                    PowerState::Discharging
                };
                true
            } else {
                false
            }
        }
        SsNova7 => {
            let d = if b[0] == 0 && b.len() >= 5 && b[1] == 0xB0 { &b[1..] } else { b };
            if d.len() >= 4 && d[0] == 0xB0 && d[1] == 0x03 && d[3] != 0 {
                out.battery_percent = Some(if d[2] <= 4 { d[2] * 25 } else { d[2].min(100) });
                out.power_state = if matches!(d[3], 1 | 2) {
                    PowerState::Charging
                } else {
                    PowerState::Discharging
                };
                true
            } else {
                false
            }
        }
        SsNova5 => {
            let d = if b[0] == 0 && b.len() >= 6 && b[1] == 0xB0 { &b[1..] } else { b };
            if d.len() >= 5 && d[0] == 0xB0 && d[1] != 0x02 && d[3] <= 100 {
                out.battery_percent = Some(d[3]);
                out.power_state = if d[4] == 1 {
                    PowerState::Charging
                } else {
                    PowerState::Discharging
                };
                true
            } else {
                false
            }
        }
        SsArctis7Plus => {
            let d = if b[0] == 0 && b.len() >= 5 && b[1] == 0xB0 { &b[1..] } else { b };
            if d.len() >= 4 && d[0] == 0xB0 && d[1] != 0x01 && d[2] <= 4 {
                out.battery_percent = Some(d[2] * 25);
                out.is_estimated = true;
                out.power_state = if d[3] == 1 {
                    PowerState::Charging
                } else {
                    PowerState::Discharging
                };
                true
            } else {
                false
            }
        }
        SsNovaPro => {
            if b.len() >= 16 && b[0] == 0x06 && b[15] != 1 && b[6] <= 8 {
                out.battery_percent = Some(round_div(b[6] as u32 * 100, 8));
                out.is_estimated = true;
                out.power_state = if b[15] == 2 {
                    PowerState::Charging
                } else {
                    PowerState::Discharging
                };
                true
            } else {
                false
            }
        }
        SsNovaElite => {
            if b.len() >= 16 && b[0] == 0x01 && b[1] == 0xB0 && b[14] != 1 && b[6] <= 100 {
                out.battery_percent = Some(b[6]);
                out.power_state = if b[15] == 2 {
                    PowerState::Charging
                } else {
                    PowerState::Discharging
                };
                true
            } else {
                false
            }
        }
        SsArctis1 => {
            if b.len() >= 4 && b[2] != 1 && b[3] <= 100 {
                out.battery_percent = Some(b[3]);
                true
            } else {
                false
            }
        }
        SsArctis7 => {
            if b.len() >= 4 && b[0] == 0x06 && b[1] == 0x18 && b[2] > 0 {
                out.battery_percent = Some(b[2].min(100));
                true
            } else {
                false
            }
        }
        SsArctis9 => {
            let d = if b[0] == 0 && b.len() >= 6 && b[1] == 0xAA { &b[1..] } else { b };
            if d.len() >= 5 && d[0] == 0xAA && d[1] == 1 {
                let raw = d[3].clamp(0x64, 0x9A);
                out.battery_percent = Some(((raw - 0x64) as u32 * 100 / (0x9A - 0x64)) as u8);
                out.power_state = if d[4] == 1 {
                    PowerState::Charging
                } else {
                    PowerState::Discharging
                };
                true
            } else {
                false
            }
        }
        SsGameBuds => {
            let d = if b[0] == 0 && b.len() >= 8 && b[1] == 0xB0 { &b[1..] } else { b };
            if d.len() < 7 || d[0] != 0xB0 {
                return false;
            }
            let l = (d[3] == 3 && d[5] <= 100).then_some(d[5]);
            let r = (d[4] == 3 && d[6] <= 100).then_some(d[6]);
            match (l, r) {
                (Some(lv), Some(rv)) => out.battery_percent = Some(lv.min(rv)),
                (Some(lv), None) | (None, Some(lv)) => out.battery_percent = Some(lv),
                (None, None) => return false,
            }
            true
        }
        _ => false,
    })
    .then(|| out.clone())
}

fn query_hyperx_family(
    e: &ProtoEntry,
    info: &HidInterfaceInfo,
    out: &mut RawReading,
) -> Option<RawReading> {
    let dev = HidHandle::open(&info.path_wide, true, true)?;
    if dev.output_len < 8 || !dev.can_read {
        return None;
    }
    let olen = dev.output_len.min(65);
    let mut req = [0u8; 65];
    match e.variant {
        HxGen1 | HxKingston => {
            req[0] = 0x06;
            req[1] = if e.variant == HxGen1 { 0xFF } else { 0x00 };
            req[2] = 0xBB;
            req[3] = 0x02;
        }
        HxGen2 => {
            req[0] = 0x66;
            req[1] = 0x89;
        }
        HxHaste2 | HxAlpha2 => {
            req[0] = 0x50;
            req[1] = 0x02;
        }
        HxCloud3S => {
            req[0] = 0x0C;
            req[5] = 0x06;
        }
        HxAlphaWireless => {
            req[0] = 0x21;
            req[1] = 0xBB;
            req[2] = 0x0B;
        }
        HxFlight => {
            req[0] = 0x21;
            req[1] = 0xFF;
            req[2] = 0x05;
        }
        HxAiroha => {
            req[0] = 0x05;
            req[1] = 0x5A;
            req[2] = 0x04;
            req[4] = 0xD6;
            req[5] = 0x0C;
        }
        _ => return None,
    }

    query_out_and_parse(&dev, &req[..olen], e.variant == HxKingston, 6, 95, 4, |b| match e.variant {
        HxGen1 if b.len() >= 8 && b[0] == 0x06 && b[2] == 0xBB && b[3] == 0x02 && b[7] <= 100 => {
            out.battery_percent = Some(b[7]);
            true
        }
        HxKingston if b.len() >= 8 && b[0] == 0x0B && b[2] == 0xBB && b[3] == 0x02 && b[7] <= 100 => {
            out.battery_percent = Some(b[7]);
            true
        }
        HxGen2 if b.len() >= 5 && b[0] == 0x66 && b[1] == 0x89 && (b[2] | b[3]) != 0 && b[4] <= 100 => {
            out.battery_percent = Some(b[4]);
            true
        }
        HxHaste2 if b.len() >= 8 && b[0] == 0x51 && b[1] == 0x02 && b[2] <= 100 => {
            out.battery_percent = Some(b[2]);
            out.power_state = match b[3] {
                2 => PowerState::Full,
                1 => PowerState::Charging,
                _ => PowerState::Discharging,
            };
            true
        }
        HxAlpha2 if b.len() >= 7 && b[0] == 0x51 && b[1] == 0x02 && b[2] <= 100 => {
            out.battery_percent = Some(b[2]);
            out.power_state = if (b[6] & 0x80) != 0 {
                PowerState::Charging
            } else {
                PowerState::Discharging
            };
            true
        }
        HxCloud3S if b.len() >= 7 && b[0] == 0x0C && b[5] == 0x06 && b[6] <= 100 => {
            out.battery_percent = Some(b[6]);
            true
        }
        HxAlphaWireless if b.len() >= 4 && b[0] == 0x21 && b[1] == 0xBB && b[2] == 0x0B && b[3] <= 100 => {
            out.battery_percent = Some(b[3]);
            true
        }
        HxFlight if b.len() >= 15 => {
            let mv = u16::from_be_bytes([b[3], b[4]]);
            if mv > 0x100B {
                out.battery_percent = Some(100);
                out.power_state = PowerState::Charging;
                true
            } else if let Some(p) = mv_to_percent(mv, CurveId::HyperXFlight) {
                out.battery_percent = Some(p);
                out.is_estimated = true;
                true
            } else {
                false
            }
        }
        HxAiroha if b.len() >= 9 => {
            let d = if b[0] != 0x05 && b.len() >= 10 && b[1] == 0x05 { &b[1..] } else { b };
            if d.len() >= 9 && d[0] == 0x05 && d[8] <= 100 {
                out.battery_percent = Some(d[8]);
                true
            } else {
                false
            }
        }
        _ => false,
    })
    .then(|| out.clone())
}

fn query_rapoo_family(
    e: &ProtoEntry,
    info: &HidInterfaceInfo,
    passive_ms: u32,
    out: &mut RawReading,
) -> Option<RawReading> {
    match e.variant {
        RapooMouseR7 => {
            let dev = HidHandle::open(&info.path_wide, false, true)?;
            let mut buf = [0u8; 68];
            let parse_r7 = |b: &[u8], out: &mut RawReading| -> bool {
                let mut d = if b[0] == 0x07 && b.len() >= 9 { &b[1..] } else { return false };
                if d[0] == 0xB0 && d.len() >= 9 {
                    d = &d[1..];
                }
                if d.len() < 8 || !matches!(d[6], 1..=3) || d[7] > 100 {
                    return false;
                }
                if d[6] == 1 && d[7] == 0 && d[2..6].iter().all(|&x| x == 0) {
                    return false;
                }
                out.battery_percent = Some(d[7]);
                out.power_state = match d[6] {
                    3 => PowerState::Full,
                    2 => PowerState::Charging,
                    _ => PowerState::Discharging,
                };
                true
            };
            let ilen = dev.input_len.clamp(9, 65);
            if dev.get_input_report(0x07, &mut buf[..ilen]) && parse_r7(&buf[..ilen], out) {
                return Some(out.clone());
            }
            if dev.can_read {
                for _ in 0..3 {
                    if let Some(n) = dev.read_input(&mut buf, passive_ms.min(180))
                        && n >= 9
                        && parse_r7(&buf[..n], out)
                    {
                        return Some(out.clone());
                    }
                }
            }
            None
        }
        RapooGen1Ba => {
            let dev = HidHandle::open(&info.path_wide, true, true)?;
            if dev.output_len < 8 || !dev.can_read {
                return None;
            }
            let target = if info.pid == 0x186A {
                0xF7
            } else if matches!(info.pid & 0xFF00, 0x1200 | 0x1600 | 0x1800) {
                0xA5
            } else {
                0xFF
            };
            let mut req = [0u8; 64];
            req[0] = 0xBA;
            req[1] = target;
            req[2] = 0xAA;
            let olen = dev.output_len.min(64);
            query_out_and_parse(&dev, &req[..olen], true, 6, 90, 4, |b| {
                if b[0] == 0xBB && b.len() >= 7 && matches!(b[5], 1 | 2) && b[6] <= 100 {
                    if b[6] == 0 && b[5] == 1 {
                        return false;
                    }
                    out.battery_percent = Some(b[6]);
                    out.power_state = if b[5] == 2 {
                        PowerState::Charging
                    } else {
                        PowerState::Discharging
                    };
                    return true;
                }
                let d = if b[0] == 0xBA && b.len() >= 4 { &b[1..] } else { b };
                if d.len() >= 3 && d[0] == 1 && matches!(d[1], 1 | 2) && d[2] <= 100 && !(d[2] == 0 && d[1] == 1) {
                    out.battery_percent = Some(d[2]);
                    out.power_state = if d[1] == 2 {
                        PowerState::Charging
                    } else {
                        PowerState::Discharging
                    };
                    true
                } else {
                    false
                }
            })
            .then(|| out.clone())
        }
        RapooVisionAp => {
            let dev = HidHandle::open(&info.path_wide, true, true)?;
            if dev.output_len < 64 || !dev.can_read {
                return None;
            }
            let mut req = [0u8; 64];
            req[0] = 0x04;
            req[3] = 0xAD;
            req[4] = 0x06;
            let sum: u16 = 0xAD + 0x06;
            req[1] = (sum & 0xFF) as u8;
            req[2] = (sum >> 8) as u8;
            query_out_and_parse(&dev, &req, false, 5, 90, 10, |b| {
                let d = if b[0] == 0x04 && b.len() >= 10 && b[3] == 0xAD { &b[1..] } else { b };
                if d.len() >= 9 && d[2] == 0xAD && d[7] <= 100 && d[8] <= 1 {
                    out.battery_percent = Some(d[7]);
                    out.power_state = if d[8] == 1 {
                        PowerState::Charging
                    } else {
                        PowerState::Discharging
                    };
                    true
                } else {
                    false
                }
            })
            .then(|| out.clone())
        }
        RapooKbBd => {
            let dev = HidHandle::open(&info.path_wide, false, true)?;
            let mut buf = [0u8; 64];
            for _ in 0..3 {
                if let Some(n) = dev.read_input(&mut buf, passive_ms.min(200))
                    && n >= 9
                    && buf[0] == 0xBD
                    && buf[1] == 0x01
                    && matches!(buf[7], 1 | 2)
                    && buf[8] <= 100
                {
                    out.battery_percent = Some(buf[8]);
                    out.power_state = if buf[7] == 2 {
                        PowerState::Charging
                    } else {
                        PowerState::Discharging
                    };
                    return Some(out.clone());
                }
            }
            None
        }
        _ => None,
    }
}

fn query_esports_mice(
    e: &ProtoEntry,
    info: &HidInterfaceInfo,
    all: &[HidInterfaceInfo],
    out: &mut RawReading,
) -> Option<RawReading> {
    match e.variant {
        ZowieEcCw => {
            if info.output_len != 65 || (info.usage_page < 0xFF00 && info.usage_page != 0x00FF) {
                return None;
            }
            let dev = HidHandle::open(&info.path_wide, true, true)?;
            let mut req = [0u8; 65];
            req[0] = 0x00;
            req[1] = 0xA5;
            req[2] = 0x03;
            query_out_and_parse(&dev, &req, true, 4, 150, 3, |b| {
                let mv = u16::from_le_bytes([b[0], b[1]]);
                if !(3000..=4500).contains(&mv) {
                    return false;
                }
                out.voltage_mv = Some(mv);
                out.battery_percent = if (1..=100).contains(&b[2]) {
                    Some(b[2])
                } else {
                    mv_to_percent(mv, CurveId::ZowieMouse)
                };
                if info.pid == 0x8005 {
                    out.power_state = PowerState::Charging;
                }
                out.battery_percent.is_some()
            })
            .then(|| out.clone())
        }
        ZowieDwSplit => {
            if info.output_len != 16 {
                return None;
            }
            let rep_if = all.iter().find(|s| {
                s.vid == info.vid
                    && s.pid == info.pid
                    && s.group_key == info.group_key
                    && s.usage_page == 0xFF04
                    && s.input_len == 16
            })?;
            let in_dev = HidHandle::open(&rep_if.path_wide, false, true)?;
            let out_dev = HidHandle::open(&info.path_wide, true, false)?;
            in_dev.flush();
            let mut req = [0u8; 16];
            req[0] = 0x08;
            req[1] = 0xB4;
            req[2] = 0x15;
            if !out_dev.write_output_intr(&req) {
                return None;
            }
            let mut resp = [0u8; 32];
            for _ in 0..5 {
                if let Some(n) = in_dev.read_input(&mut resp, 160)
                    && n >= 5
                    && resp[0] == 0x09
                    && resp[1] != 0xE6
                    && resp[4] == 0xC8
                {
                    let mv = (u16::from_be_bytes([resp[1], resp[2]])) * 10;
                    if let Some(pct) = mv_to_percent(mv, CurveId::ZowieMouse) {
                        out.voltage_mv = Some(mv);
                        out.battery_percent = Some(pct);
                        out.is_estimated = true;
                        return Some(out.clone());
                    }
                }
            }
            None
        }
        VaxeeF0E => {
            if info.feature_len < 6 {
                return None;
            }
            let dev = HidHandle::open(&info.path_wide, true, false)?;
            let mut r = [0u8; 64];
            let flen = dev.feature_len.min(64);
            if dev.get_feature(0x0E, &mut r[..flen]) && r[5] <= 20 && r[5] > 0 {
                out.battery_percent = Some(r[5] * 5);
                out.is_estimated = true;
                return Some(out.clone());
            }
            None
        }
        FinalmouseUlx => {
            let dev = HidHandle::open(&info.path_wide, true, true)?;
            if dev.output_len < 8 || !dev.can_read {
                return None;
            }
            let mut req = [0u8; 64];
            req[0] = 0x02;
            req[1] = 0x09;
            let olen = dev.output_len.min(64);
            query_out_and_parse(&dev, &req[..olen], true, 5, 90, 6, |b| {
                if b.len() >= 6 && b[1] == 0x09 && (1..=100).contains(&b[4]) {
                    out.battery_percent = Some(b[4]);
                    out.power_state = if b[5] != 0 {
                        PowerState::Charging
                    } else {
                        PowerState::Discharging
                    };
                    true
                } else {
                    false
                }
            })
            .then(|| out.clone())
        }
        NinjutsoV2Sprime => {
            if info.feature_len < 32 {
                return None;
            }
            let dev = HidHandle::open(&info.path_wide, true, false)?;
            let flen = dev.feature_len.min(64);
            let mut req = [0u8; 64];
            req[0] = 0x05;
            req[1] = 0x15;
            req[4] = 0x01;
            for attempt in 0..3 {
                if attempt > 0 {
                    unsafe {
                        Sleep(60);
                    }
                }
                if !dev.set_feature(&req[..flen]) {
                    break;
                }
                unsafe {
                    Sleep(20);
                }
                let mut r = [0u8; 64];
                if dev.get_feature(0x05, &mut r[..flen])
                    && r[0] == 0x05
                    && r[1] == 0x15
                    && r[9] <= 100
                {
                    if e.conn == R24 && r[12] == 0 {
                        return None;
                    }
                    let full = r[11] != 0;
                    out.battery_percent = Some(if full { 100 } else { r[9] });
                    out.power_state = if full {
                        PowerState::Full
                    } else if r[10] != 0 {
                        PowerState::Charging
                    } else {
                        PowerState::Discharging
                    };
                    return Some(out.clone());
                }
            }
            None
        }
        NinjutsoV3 => {
            if info.feature_len < 16 {
                return None;
            }
            let dev = HidHandle::open(&info.path_wide, true, false)?;
            let flen = dev.feature_len.min(32);
            let mut req = [0u8; 32];
            req[0] = 0x06;
            req[1] = 0x12;
            if dev.set_feature(&req[..flen]) {
                unsafe {
                    Sleep(25);
                }
                let mut r = [0u8; 32];
                if dev.get_feature(0x06, &mut r[..flen]) && (1..=100).contains(&r[6]) {
                    out.battery_percent = Some(r[6]);
                    out.power_state = if r[7] != 0 {
                        PowerState::Charging
                    } else {
                        PowerState::Discharging
                    };
                    return Some(out.clone());
                }
            }
            None
        }
        _ => None,
    }
}

fn query_extended_families(
    e: &ProtoEntry,
    info: &HidInterfaceInfo,
    out: &mut RawReading,
) -> Option<RawReading> {
    match e.variant {
        ViaRawHid => {
            // Skip known non-battery QMK keyboards or already-handled vendors
            if info.output_len < 32 {
                return None;
            }
            let dev = HidHandle::open(&info.path_wide, true, true)?;
            if !dev.can_read {
                return None;
            }
            let mut req = [0u8; 33];
            let off = usize::from(dev.output_len == 33);
            req[off] = 0x08;
            req[off + 1] = 0x00;
            req[off + 2] = 0x07;
            let olen = dev.output_len.min(33);
            query_out_and_parse(&dev, &req[..olen], true, 3, 60, 5, |b| {
                let d = if b[0] == 0 && b.len() >= 6 { &b[1..] } else { b };
                if d[0] == 0x08 && d[1] == 0x00 && d[2] == 0x07 && (1..=100).contains(&d[3]) {
                    out.battery_percent = Some(d[3]);
                    true
                } else {
                    false
                }
            })
            .then(|| out.clone())
        }
        KeychronKb => {
            let dev = HidHandle::open(&info.path_wide, true, true)?;
            let mut req = [0u8; 64];
            let off = usize::from(dev.output_len == 33 || dev.output_len == 65);
            req[off] = 0xB3;
            req[off + 1] = 0x06;
            let olen = dev.output_len.clamp(8, 64);
            query_out_and_parse(&dev, &req[..olen], true, 5, 80, 6, |b| {
                let d = if b[0] == 0 && b.len() >= 7 { &b[1..] } else { b };
                if d[0] == 0xB4 && d[1] == 0x06 && (1..=100).contains(&d[2]) {
                    out.battery_percent = Some(d[2]);
                    out.power_state = if d[3] == 1 {
                        PowerState::Charging
                    } else {
                        PowerState::Discharging
                    };
                    true
                } else {
                    false
                }
            })
            .then(|| out.clone())
        }
        KeychronMouse1K => {
            if info.feature_len < 16 {
                return None;
            }
            let dev = HidHandle::open(&info.path_wide, true, false)?;
            let mut r = [0u8; 32];
            let flen = dev.feature_len.min(32);
            if dev.get_feature(0x51, &mut r[..flen]) && (1..=100).contains(&r[6]) {
                out.battery_percent = Some(r[6]);
                return Some(out.clone());
            }
            None
        }
        KeychronMouse4K8K => {
            let dev = HidHandle::open(&info.path_wide, true, true)?;
            let mut req = [0u8; 64];
            req[0] = if info.usage_page == 0xFFC1 { 0x01 } else { 0x41 };
            req[1] = 0x81;
            req[2] = 0x01;
            let olen = dev.output_len.clamp(8, 64);
            query_out_and_parse(&dev, &req[..olen], true, 5, 80, 8, |b| {
                if b.len() >= 8 && b[1] == 0x81 && (1..=100).contains(&b[5]) {
                    out.battery_percent = Some(b[5]);
                    out.power_state = if b[6] == 1 {
                        PowerState::Charging
                    } else {
                        PowerState::Discharging
                    };
                    true
                } else {
                    false
                }
            })
            .then(|| out.clone())
        }
        MchoseBy20B => {
            let dev = HidHandle::open(&info.path_wide, true, true)?;
            if dev.output_len < 16 || dev.output_len > 32 || !dev.can_read {
                return None;
            }
            let olen = dev.output_len.clamp(16, 20);
            dev.drain_inputs(4);

            let mut cmd0 = [0u8; 20];
            cmd0[0] = 0x13;
            cmd0[1] = 0x4A;
            cmd0[2] = 0x01;
            cmd0[19] = crc_sum_range(&cmd0, 0, 18); // 0x5E (standard BY / Bytech916)

            let mut cmd1 = [0u8; 20];
            cmd1[0] = 0x13;
            cmd1[1] = 0x4A;
            cmd1[2] = 0x01;
            cmd1[8] = 0x5E; // khub916 checksum at byte [8]

            let mut cmd2 = [0u8; 20];
            cmd2[0] = 0x13;
            cmd2[1] = 0xCA;
            cmd2[19] = crc_sum_range(&cmd2, 0, 18); // 0xDD (LEOBOG fallback)

            let cmds: &[&[u8; 20]] = if info.vid == 0x258A {
                &[&cmd0, &cmd1]
            } else {
                &[&cmd0, &cmd1, &cmd2]
            };

            let mut resp = [0u8; 260];
            for cmd in cmds {
                if !dev.write_output_intr(&cmd[..olen]) {
                    continue;
                }
                for _ in 0..5 {
                    let Some(n) = dev.read_input(&mut resp, 200) else {
                        break;
                    };
                    if n >= 7 && parse_mchose_by_wireless(&resp[..n], out) {
                        return Some(out.clone());
                    }
                }
            }
            None
        }
        MchoseHid4D | MchoseQhwKb => {
            let dev = HidHandle::open(&info.path_wide, true, true)?;
            let mut req = [0u8; 65];
            req[0] = 0x4D;
            req[1] = 0x03;
            req[2] = 0x04;
            req[3] = 0x09;
            let olen = dev.output_len.clamp(20, 65);
            query_out_and_parse(&dev, &req[..olen], true, 5, 80, 10, |b| {
                let d = if b[0] == 0x4D { b } else if b.len() >= 11 && b[1] == 0x4D { &b[1..] } else { return false };
                if d.len() >= 9 && (1..=100).contains(&d[7]) {
                    out.battery_percent = Some(d[7]);
                    out.power_state = if d[8] != 0 {
                        PowerState::Charging
                    } else {
                        PowerState::Discharging
                    };
                    true
                } else {
                    false
                }
            })
            .then(|| out.clone())
        }
        MchoseM7 | MchoseG7 => {
            let dev = HidHandle::open(&info.path_wide, true, true)?;
            let mut req = [0u8; 65];
            let off = usize::from(dev.output_len == 65 || dev.output_len == 33);
            req[off] = if e.variant == MchoseG7 { 0x55 } else { 0xAA };
            req[off + 1] = 0x30;
            let olen = dev.output_len.clamp(16, 65);
            query_out_and_parse(&dev, &req[..olen], true, 5, 80, 10, |b| {
                let d = if b[0] == 0 && b.len() >= 11 { &b[1..] } else { b };
                if d.len() >= 10 && matches!(d[0], 0xAA | 0x55) && d[1] == 0x30 && (1..=100).contains(&d[8]) {
                    out.battery_percent = Some(d[8]);
                    out.power_state = if d[9] != 0 {
                        PowerState::Charging
                    } else {
                        PowerState::Discharging
                    };
                    true
                } else {
                    false
                }
            })
            .then(|| out.clone())
        }
        MchoseV9Hs => {
            let dev = HidHandle::open(&info.path_wide, true, true)?;
            let mut req = [0u8; 64];
            req[0] = 0x55;
            req[1] = 0x65;
            req[2] = 0x01;
            let olen = dev.output_len.clamp(4, 64);
            query_out_and_parse(&dev, &req[..olen], true, 5, 90, 4, |b| {
                let d = if b[0] == 0x55 && b[1] == 0x65 { &b[1..] } else { b };
                if d.len() >= 3 && d[0] == 0x65 && d[2] != 26 && (1..=100).contains(&d[1]) {
                    out.battery_percent = Some(d[1]);
                    out.power_state = match d[2] {
                        4 => PowerState::Full,
                        3 => PowerState::Charging,
                        _ => PowerState::Discharging,
                    };
                    true
                } else {
                    false
                }
            })
            .then(|| out.clone())
        }
        CherryMx30S => {
            let dev = HidHandle::open(&info.path_wide, true, true)?;
            let mut req = [0u8; 64];
            req[..6].copy_from_slice(&[0x04, 0x72, 0x00, 0x1A, 0x03, 0x55]);
            let olen = dev.output_len.clamp(16, 64);
            query_out_and_parse(&dev, &req[..olen], true, 5, 90, 10, |b| {
                if b.len() >= 10 && b[0] == 0x04 && b[3] == 0x1A && (1..=100).contains(&b[8]) {
                    out.battery_percent = Some(b[8]);
                    out.power_state = if b[9] == 1 {
                        PowerState::Charging
                    } else {
                        PowerState::Discharging
                    };
                    true
                } else {
                    false
                }
            })
            .then(|| out.clone())
        }
        SemicoAa55 => {
            if info.feature_len < 8 {
                return None;
            }
            let dev = HidHandle::open(&info.path_wide, true, false)?;
            let flen = dev.feature_len.min(65);
            let mut req = [0u8; 65];
            req[1..6].copy_from_slice(&[0xAA, 0x55, 0xCC, 0x33, 0x0E]);
            if dev.set_feature(&req[..flen]) {
                unsafe {
                    Sleep(25);
                }
                let mut r = [0u8; 65];
                if dev.get_feature(0x00, &mut r[..flen]) {
                    let p = if r[0] == 0xAA { &r[..] } else { &r[1..] };
                    if p.len() >= 7 && p[0] == 0xAA && p[1] == 0x55 && p[6] != 0 && p[5] <= 100 {
                        out.battery_percent = Some(p[5]);
                        out.power_state = match p[6] {
                            3 => PowerState::Full,
                            1 => PowerState::Charging,
                            _ => PowerState::Discharging,
                        };
                        return Some(out.clone());
                    }
                }
            }
            None
        }
        RongyuanF7 => {
            if info.feature_len < 64 {
                return None;
            }
            let dev = HidHandle::open(&info.path_wide, true, false)?;
            let flen = dev.feature_len.min(65);
            let off = usize::from(flen >= 65);
            let mut req = [0u8; 65];
            let mut r = [0u8; 65];
            for rid in [0x00u8, 0x03u8] {
                req.fill(0);
                if off == 1 {
                    req[0] = rid;
                }
                req[off] = 0xF7;
                req[off + 7] = 0x08; // 255 - (0xF7 & 255)
                if dev.set_feature(&req[..flen]) {
                    for wait in [35u32, 50u32] {
                        unsafe {
                            Sleep(wait);
                        }
                        if dev.get_feature(rid, &mut r[..flen])
                            && parse_rongyuan_f7(&r[..flen], out)
                        {
                            // Query 0x82 charging status if F7 report did not report charging.
                            if out.power_state != PowerState::Charging {
                                req.fill(0);
                                if off == 1 {
                                    req[0] = rid;
                                }
                                req[off] = 0x82;
                                req[off + 7] = 0x7D; // 255 - 0x82
                                if dev.set_feature(&req[..flen]) {
                                    unsafe {
                                        Sleep(25);
                                    }
                                    if dev.get_feature(rid, &mut r[..flen])
                                        && parse_rongyuan_82(&r[..flen]) == Some(PowerState::Charging)
                                    {
                                        out.power_state = PowerState::Charging;
                                        out.asleep = false;
                                    }
                                }
                            }
                            return Some(out.clone());
                        }
                    }
                }
            }
            None
        }
        WobRainy75V2 | PmoWave75 | AulaKbdAa => {
            let dev = HidHandle::open(&info.path_wide, true, true)?;
            let mut req = [0u8; 65];
            let off = usize::from(dev.output_len == 33 || dev.output_len == 65);
            if e.variant == WobRainy75V2 {
                req[off..off + 4].copy_from_slice(&[0xBE, 0xBB, 0x04, 0xED]);
            } else {
                req[off..off + 3].copy_from_slice(&[0xAA, 0x10, 0x18]);
            }
            let olen = dev.output_len.clamp(32, 65);
            query_out_and_parse(&dev, &req[..olen], true, 5, 90, 27, |b| {
                let d = if b[0] == 0 && b.len() >= 28 { &b[1..] } else { b };
                if d.len() >= 27 && d[0] == 0x55 && d[1] == 0x10 && (1..=100).contains(&d[25]) {
                    out.battery_percent = Some(d[25]);
                    out.power_state = if d[26] != 0 {
                        PowerState::Charging
                    } else {
                        PowerState::Discharging
                    };
                    true
                } else {
                    false
                }
            })
            .then(|| out.clone())
        }
        Durgod82 => {
            if info.feature_len < 6 {
                return None;
            }
            let dev = HidHandle::open(&info.path_wide, true, false)?;
            let mut r = [0u8; 64];
            let flen = dev.feature_len.min(64);
            if dev.get_feature(0x82, &mut r[..flen]) && (1..=100).contains(&r[3]) {
                out.battery_percent = Some(r[3]);
                return Some(out.clone());
            }
            None
        }
        DareuTgKb => {
            if info.feature_len < 65 {
                return None;
            }
            let dev = HidHandle::open(&info.path_wide, false, false)?;
            let mut req = [0u8; 65];
            req[0] = 0x07;
            req[1] = 0x80;
            req[2] = 0x10;
            if dev.set_feature(&req) {
                unsafe {
                    Sleep(30);
                }
                let mut r = [0u8; 65];
                if dev.get_feature(0x07, &mut r) && r[1] == 0x80 && (1..=100).contains(&r[4]) {
                    out.battery_percent = Some(r[4]);
                    out.power_state = if r[5] != 0 {
                        PowerState::Charging
                    } else {
                        PowerState::Discharging
                    };
                    return Some(out.clone());
                }
            }
            None
        }
        AulaSc580 => {
            if info.feature_len < 16 {
                return None;
            }
            let dev = HidHandle::open(&info.path_wide, false, false)?;
            let flen = dev.feature_len.min(33);
            let mut req = [0u8; 33];
            req[0] = 0x0F;
            req[1] = 0x30;
            if dev.set_feature(&req[..flen]) {
                unsafe {
                    Sleep(30);
                }
                let mut r = [0u8; 33];
                if dev.get_feature(0x0F, &mut r[..flen]) && r[3] == 0 && (1..=100).contains(&r[14]) {
                    out.battery_percent = Some(r[14]);
                    out.power_state = if r[15] != 0 {
                        PowerState::Charging
                    } else {
                        PowerState::Discharging
                    };
                    return Some(out.clone());
                }
            }
            None
        }
        Langtu20 => {
            let dev = HidHandle::open(&info.path_wide, true, true)?;
            let mut req = [0u8; 33];
            req[0] = 0x00;
            req[1] = 0x20;
            req[2] = 0x01;
            req[32] = 0x21;
            let olen = dev.output_len.clamp(32, 33);
            query_out_and_parse(&dev, &req[..olen], true, 5, 80, 5, |b| {
                let d = if b[0] == 0 && b.len() >= 5 && b[1] == 0x20 { &b[1..] } else { b };
                if d.len() >= 4 && d[0] == 0x20 && d[1] == 1 && (1..=100).contains(&d[3]) {
                    out.battery_percent = Some(d[3]);
                    true
                } else {
                    false
                }
            })
            .then(|| out.clone())
        }
        DeluxM618 => {
            let dev = HidHandle::open(&info.path_wide, true, true)?;
            let mut req = [0u8; 64];
            req[0] = 0x04;
            req[1] = 0x20;
            req[3] = 0x1A;
            req[4] = 0x06;
            let olen = dev.output_len.clamp(16, 64);
            query_out_and_parse(&dev, &req[..olen], true, 5, 90, 10, |b| {
                if b.len() >= 10 && b[0] == 0x04 && b[3] == 0x1A && (1..=100).contains(&b[8]) {
                    out.battery_percent = Some(b[8]);
                    out.power_state = if b[9] != 0 {
                        PowerState::Charging
                    } else {
                        PowerState::Discharging
                    };
                    true
                } else {
                    false
                }
            })
            .then(|| out.clone())
        }
        DeluxM800 => {
            if info.feature_len < 20 {
                return None;
            }
            let dev = HidHandle::open(&info.path_wide, false, false)?;
            let flen = dev.feature_len.min(33);
            let mut req = [0u8; 33];
            req[0] = 0x0C;
            req[1] = 0x01;
            req[2] = 0x20;
            if dev.set_feature(&req[..flen]) {
                unsafe {
                    Sleep(25);
                }
                let mut r = [0u8; 33];
                if dev.get_feature(0x0C, &mut r[..flen]) && r[2] == 0x20 && (1..=100).contains(&r[18]) {
                    out.battery_percent = Some(r[18]);
                    out.power_state = match r[19] {
                        2 => PowerState::Full,
                        1 => PowerState::Charging,
                        _ => PowerState::Discharging,
                    };
                    return Some(out.clone());
                }
            }
            None
        }
        Eweadn30 => {
            let dev = HidHandle::open(&info.path_wide, true, true)?;
            let mut req = [0u8; 33];
            req[0] = 0x00;
            req[1] = 0x10;
            req[32] = crc_sum_range(&req, 5, 31);
            let olen = dev.output_len.clamp(16, 33);
            query_out_and_parse(&dev, &req[..olen], true, 5, 90, 4, |b| {
                let d = if b[0] == 0 && b.len() >= 5 { &b[1..] } else { b };
                if d[0] == 0xC1 && d.len() >= 4 && (1..=100).contains(&d[2]) {
                    out.battery_percent = Some(d[2]);
                    out.power_state = if d[3] != 0 {
                        PowerState::Charging
                    } else {
                        PowerState::Discharging
                    };
                    true
                } else if matches!(d[0], 0x10 | 0x30) && d.len() >= 15 && d[1] == 0 && d[13] <= 100 && d[14] != 0 {
                    out.battery_percent = Some(d[13]);
                    out.power_state = if d[12] != 0 {
                        PowerState::Charging
                    } else {
                        PowerState::Discharging
                    };
                    true
                } else {
                    false
                }
            })
            .then(|| out.clone())
        }
        EweadnYdx => {
            let dev = HidHandle::open(&info.path_wide, false, true)?;
            let mut buf = [0u8; 64];
            for _ in 0..3 {
                if let Some(n) = dev.read_input(&mut buf, 150)
                    && n >= 6
                    && buf[0] == 0x04
                    && buf[1] != 0
                    && (1..=100).contains(&buf[4])
                {
                    let st = buf[5];
                    out.battery_percent = Some(if st == 2 { 100 } else { buf[4] });
                    out.power_state = match st {
                        2 => PowerState::Full,
                        1 => PowerState::Charging,
                        _ => PowerState::Discharging,
                    };
                    return Some(out.clone());
                }
            }
            None
        }
        BycomboG5Ms => {
            if info.feature_len < 9 {
                return None;
            }
            let dev = HidHandle::open(&info.path_wide, false, false)?;
            let flen = dev.feature_len.min(520);
            let mut req = vec![0u8; flen];
            req[0] = 0x09;
            req[2] = 0x09;
            req[4] = 0x01;
            req[6] = 0x01;
            req[1] = crc_sum_range(&req, 2, flen - 1);
            if dev.set_feature(&req) {
                unsafe {
                    Sleep(35);
                }
                let mut r = vec![0u8; flen];
                if dev.get_feature(0x09, &mut r) && r[2] == 0x09 && (1..=100).contains(&r[8]) {
                    out.battery_percent = Some(r[8]);
                    return Some(out.clone());
                }
            }
            None
        }
        ValkyriePar => {
            if info.feature_len < 7 {
                return None;
            }
            let dev = HidHandle::open(&info.path_wide, false, false)?;
            let flen = dev.feature_len.min(64);
            let mut r = [0u8; 64];
            if dev.get_feature(0x03, &mut r[..flen]) && r[4] == 0x02 && (1..=100).contains(&(r[6] & 0x7F)) {
                out.battery_percent = Some(r[6] & 0x7F);
                out.power_state = if (r[6] & 0x80) != 0 {
                    PowerState::Charging
                } else {
                    PowerState::Discharging
                };
                return Some(out.clone());
            }
            None
        }
        MachenikeIton => {
            let dev = HidHandle::open(&info.path_wide, true, true)?;
            let mut req = [0u8; 64];
            req[0] = 0xA0;
            req[1] = 0x50;
            let olen = dev.output_len.clamp(8, 64);
            query_out_and_parse(&dev, &req[..olen], true, 5, 90, 5, |b| {
                if b.len() >= 5 && matches!(b[0], 0xA0 | 0xA1) && (1..=100).contains(&b[3]) {
                    out.battery_percent = Some(b[3]);
                    out.power_state = if b[4] != 0 {
                        PowerState::Charging
                    } else {
                        PowerState::Discharging
                    };
                    true
                } else {
                    false
                }
            })
            .then(|| out.clone())
        }
        Incott09 => {
            if info.feature_len >= 9 {
                let dev = HidHandle::open(&info.path_wide, false, false)?;
                let mut req = [0u8; 33];
                req[0] = 0x09;
                req[1] = 0x89;
                let flen = dev.feature_len.min(33);
                if dev.set_feature(&req[..flen]) {
                    unsafe {
                        Sleep(25);
                    }
                    let mut r = [0u8; 33];
                    if dev.get_feature(0x09, &mut r[..flen]) && (1..=100).contains(&r[4]) {
                        out.battery_percent = Some(r[4]);
                        return Some(out.clone());
                    }
                }
            }
            None
        }
        ChaosM2 => {
            let dev = HidHandle::open(&info.path_wide, true, true)?;
            let mut req = [0u8; 33];
            req[0] = 0x02;
            req[1] = 0x11;
            let olen = dev.output_len.clamp(8, 33);
            query_out_and_parse(&dev, &req[..olen], true, 5, 80, 4, |b| {
                if b[0] == 0x02 && b[1] == 0x03 && (1..=100).contains(&b[2]) {
                    out.battery_percent = Some(b[2]);
                    true
                } else {
                    false
                }
            })
            .then(|| out.clone())
        }
        MsiVersa => {
            let dev = HidHandle::open(&info.path_wide, true, true)?;
            let olen = dev.output_len.clamp(16, 65);
            let off = usize::from(olen == 65);
            let mut req = [0u8; 65];
            if info.pid == 0x1FC6 {
                req[off..off + 7].copy_from_slice(&[0x0D, 0xB0, 0x01, 0x00, 0x00, 0x00, 0x05]);
            } else {
                req[off] = 0x0F;
                req[off + 1] = 0x20;
            }
            query_out_and_parse(&dev, &req[..olen], true, 5, 120, 10, |b| {
                if info.pid == 0x1FC6 {
                    let d = if b[0] == 0 && b.len() >= 11 { &b[1..] } else { b };
                    if d.len() >= 10 && d[6] == 0x05 && (1..=100).contains(&d[8]) {
                        out.battery_percent = Some(d[8]);
                        out.power_state = if d[9] == 1 {
                            PowerState::Charging
                        } else {
                            PowerState::Discharging
                        };
                        return true;
                    }
                    false
                } else {
                    let d = if b[0] == 0 && b.len() >= 16 { &b[1..] } else { b };
                    if d.len() >= 15 && d[0] == 0x0F && d[1] == 0x20 && (1..=100).contains(&(d[14] & 0x7F)) {
                        out.battery_percent = Some(d[14] & 0x7F);
                        out.power_state = if (d[14] & 0x80) != 0 {
                            PowerState::Charging
                        } else {
                            PowerState::Discharging
                        };
                        return true;
                    }
                    false
                }
            })
            .then(|| out.clone())
        }
        CmMm712 => {
            let dev = HidHandle::open(&info.path_wide, true, true)?;
            let mut req = [0u8; 65];
            let off = usize::from(dev.output_len == 65);
            req[off] = 0x46;
            req[off + 1] = 0x81;
            let olen = dev.output_len.clamp(16, 65);
            query_out_and_parse(&dev, &req[..olen], true, 5, 90, 12, |b| {
                let d = if b[0] == 0 && b.len() >= 13 { &b[1..] } else { b };
                if d.len() >= 12 && d[0] == 0x47 && d[1] == 0x81 && (1..=100).contains(&d[10]) {
                    out.battery_percent = Some(d[10]);
                    out.power_state = if d[11] != 0 {
                        PowerState::Charging
                    } else {
                        PowerState::Discharging
                    };
                    true
                } else {
                    false
                }
            })
            .then(|| out.clone())
        }
        NzxtLift => {
            let dev = HidHandle::open(&info.path_wide, true, true)?;
            let mut req = [0u8; 64];
            req[0] = 0x4E;
            req[1] = 0x02;
            let olen = dev.output_len.clamp(16, 64);
            query_out_and_parse(&dev, &req[..olen], true, 5, 90, 23, |b| {
                if b[0] == 0x4E && b[1] == 0x02 && b[2] == 0x97 {
                    let pct = u16::from_le_bytes([b[17], b[18]]);
                    if pct <= 100 {
                        out.battery_percent = Some(pct as u8);
                        out.power_state = if (b[22] & 1) != 0 {
                            PowerState::Charging
                        } else {
                            PowerState::Discharging
                        };
                        return true;
                    }
                }
                false
            })
            .then(|| out.clone())
        }
        AlienwareKb => {
            if info.feature_len < 4 {
                return None;
            }
            let dev = HidHandle::open(&info.path_wide, false, false)?;
            let mut r = [0u8; 64];
            let flen = dev.feature_len.min(64);
            if dev.get_feature(0x0E, &mut r[..flen]) && r[1] == 0xA1 && r[2] <= 100 {
                out.battery_percent = Some(r[2]);
                out.power_state = if r[3] == 0x04 {
                    PowerState::Charging
                } else {
                    PowerState::Discharging
                };
                return Some(out.clone());
            }
            None
        }
        AlienwareAw920H => {
            let dev = HidHandle::open(&info.path_wide, true, true)?;
            if dev.output_len != 62 || dev.input_len != 62 {
                return None;
            }
            let mut req = [0u8; 62];
            req[0] = 0x06;
            req[1] = 0xC0;
            req[2] = 0x0A;
            if dev.write_output(&req) {
                let mut r = [0u8; 62];
                for _ in 0..8 {
                    unsafe {
                        Sleep(20);
                    }
                    if dev.get_input_report(0x07, &mut r)
                        && r[0] == 0x07
                        && r[1] == 0xC0
                        && r[2] == 0x0A
                        && r[3] == 0x09
                        && crc_xor(&r, 3, 12) == r[13]
                        && r[6] > 0
                    {
                        let pct = if r[8] == 1 { r[11] } else { r[6] };
                        if pct <= 100 {
                            out.battery_percent = Some(pct);
                            out.power_state = if r[7] == 1 {
                                PowerState::Charging
                            } else {
                                PowerState::Discharging
                            };
                            return Some(out.clone());
                        }
                    }
                }
            }
            None
        }
        FractalScape => {
            let dev = HidHandle::open(&info.path_wide, true, true)?;
            if dev.output_len < 4 || dev.input_len < 24 || !dev.can_read {
                return None;
            }
            let olen = dev.output_len.min(64);
            if info.pid == 0x0001 {
                let mut dreq = [0u8; 64];
                dreq[..3].copy_from_slice(&[0x02, 0x11, 0x21]);
                let mut linked = false;
                let _ = query_out_and_parse(&dev, &dreq[..olen], true, 5, 120, 6, |b| {
                    if b[0] == 0x02 && b[1] == 0x11 && b[2] == 0x21 {
                        linked = b[4] == 1;
                        true
                    } else {
                        false
                    }
                });
                if !linked {
                    return None;
                }
            }
            let mut hreq = [0u8; 64];
            hreq[..3].copy_from_slice(&[0x02, 0xF1, 0x21]);
            query_out_and_parse(&dev, &hreq[..olen], true, 6, 150, 24, |b| {
                if b[0] == 0x02 && b[1] == 0xF1 && b[2] == 0x21 && b[15] <= 100 {
                    out.battery_percent = Some(b[15]);
                    out.power_state = if b[23] == 1 {
                        PowerState::Charging
                    } else {
                        PowerState::Discharging
                    };
                    true
                } else {
                    false
                }
            })
            .then(|| out.clone())
        }
        SonyInzoneHci => {
            let dev = HidHandle::open(&info.path_wide, true, true)?;
            if dev.output_len < 64 || !dev.can_read {
                return None;
            }
            let mut req = [0u8; 64];
            let tid: u16 = 0x0002;
            req[..13].copy_from_slice(&[
                0x02, 12, 0x01, 0x00, 0xFC, 8, 0x96, 0xC3, 0x41, 0x04, 0x01,
                (tid & 0xFF) as u8,
                (tid >> 8) as u8,
            ]);
            req[13] = crc_sum_range(&req, 6, 12);
            let is_buds = out.kind == Earbuds;
            query_out_and_parse(&dev, &req, true, 6, 150, 15, |b| {
                if b[0] != 0x02 || b[2] != 0x04 || b[3] != 0xFF || b[6] != 0x96 || b[7] != 0xC3 {
                    return false;
                }
                let len = b[1] as usize;
                if !(12..=62).contains(&len) || b.len() < len + 2 || crc_sum_range(b, 5, len) != b[len + 1] {
                    return false;
                }
                if b[9] != 0x04 || !matches!(b[10], 0x10 | 0xA0) {
                    return false;
                }
                let payload = &b[13..=len];
                if is_buds {
                    if payload.len() < 6 {
                        return false;
                    }
                    let l = (payload[1] <= 100).then_some(payload[1]);
                    let r = (payload[3] <= 100).then_some(payload[3]);
                    let min_b = match (l, r) {
                        (Some(a), Some(c)) => a.min(c),
                        (Some(a), None) | (None, Some(a)) => a,
                        (None, None) => return false,
                    };
                    out.battery_percent = Some(min_b);
                    true
                } else if payload.len() >= 2 && payload[1] <= 100 {
                    out.battery_percent = Some(payload[1]);
                    out.power_state = if payload[0] != 0 {
                        PowerState::Charging
                    } else {
                        PowerState::Discharging
                    };
                    true
                } else {
                    false
                }
            })
            .then(|| out.clone())
        }
        AudezeMaxwell => {
            let dev = HidHandle::open(&info.path_wide, true, true)?;
            if info.vid == 0x046D {
                // Astro A50 Gen 5
                let mut req = [0u8; 64];
                req[..5].copy_from_slice(&[0x02, 0x0C, 0x00, 0x00, 0x06]);
                let olen = dev.output_len.clamp(8, 64);
                return query_out_and_parse(&dev, &req[..olen], true, 5, 100, 9, |b| {
                    if b[0] == 0x02 && b[1] == 0x0C && b[4] == 0x06 && b[6] <= 100 {
                        out.battery_percent = Some(b[6]);
                        out.power_state = if b[8] != 0 {
                            PowerState::Charging
                        } else {
                            PowerState::Discharging
                        };
                        true
                    } else {
                        false
                    }
                })
                .then(|| out.clone());
            }
            let mut req = [0u8; 64];
            req[..6].copy_from_slice(&[0x06, 0x09, 0x80, 0x05, 0x5A, 0x04]);
            let olen = dev.output_len.clamp(8, 64);
            query_out_and_parse(&dev, &req[..olen], true, 5, 100, 7, |b| {
                if b[0] == 0x05 && b[1] == 0x5D && b[4] == 0xD6 && b[5] == 0x0C && b[6] <= 100 {
                    out.battery_percent = Some(b[6]);
                    true
                } else {
                    false
                }
            })
            .then(|| out.clone())
        }
        JblFeature => {
            if info.feature_len < 4 {
                return None;
            }
            let dev = HidHandle::open(&info.path_wide, false, false)?;
            let mut r = [0u8; 64];
            let flen = dev.feature_len.min(64);
            if dev.get_feature(0x68, &mut r[..flen]) && r[1] != 0 && dev.get_feature(0x49, &mut r[..flen]) && r[1] <= 100 {
                out.battery_percent = Some(r[1]);
                return Some(out.clone());
            }
            None
        }
        PolyBt600 => {
            let dev = HidHandle::open(&info.path_wide, true, true)?;
            let mut req = [0u8; 64];
            req[..5].copy_from_slice(&[0x07, 0x03, 0x01, 0x0A, 0x00]);
            let olen = dev.output_len.clamp(8, 64);
            query_out_and_parse(&dev, &req[..olen], false, 5, 100, 8, |b| {
                if b[0] == 0x07 && (1..=100).contains(&b[5]) {
                    out.battery_percent = Some(b[5]);
                    true
                } else {
                    false
                }
            })
            .then(|| out.clone())
        }
        MoondropGm01 => {
            let dev = HidHandle::open(&info.path_wide, true, true)?;
            let olen = dev.output_len.clamp(8, 64);
            let mut lreq = [0u8; 64];
            lreq[..3].copy_from_slice(&[0x4B, 0x80, 0x31]);
            let mut linked = false;
            let _ = query_out_and_parse(&dev, &lreq[..olen], true, 4, 100, 5, |b| {
                if b[0] == 0x4B && b[1] == 0x80 && b[2] == 0x31 && b[3] == 1 {
                    linked = b[4] != 0;
                    true
                } else {
                    false
                }
            });
            if !linked {
                return None;
            }
            lreq[2] = 0x27;
            query_out_and_parse(&dev, &lreq[..olen], true, 5, 120, 10, |b| {
                if b[0] == 0x4B && b[1] == 0x80 && b[2] == 0x27 && b[3] == 0x06 && b[9] <= 100 {
                    out.battery_percent = Some(b[9]);
                    true
                } else {
                    false
                }
            })
            .then(|| out.clone())
        }
        IkfLinkCodec => {
            let dev = HidHandle::open(&info.path_wide, true, true)?;
            let mut req = [0u8; 64];
            req[..12].copy_from_slice(&[
                0x02, 0x55, 0x80, 0x00, 0x06, 0x00, 0xFF, 0x00, 0x02, 0xFA, 0x0C, 0xAA,
            ]);
            let olen = dev.output_len.clamp(16, 64);
            query_out_and_parse(&dev, &req[..olen], true, 5, 100, 14, |b| {
                let r = if b[0] != 0x55 && b.len() >= 15 && b[1] == 0x55 { &b[1..] } else { b };
                if r.len() < 14 || r[0] != 0x55 {
                    return false;
                }
                let p = &r[5..];
                if p.len() >= 9 && p[0] == 0xFF && p[3] == 0xFA && p[4] == 0x0C {
                    let l = (1..=100).contains(&p[5]).then_some(p[5]);
                    let rv = (1..=100).contains(&p[6]).then_some(p[6]);
                    let pct = match (l, rv) {
                        (Some(a), Some(c)) => a.min(c),
                        (Some(a), None) | (None, Some(a)) => a,
                        _ => return false,
                    };
                    out.battery_percent = Some(pct);
                    out.power_state = if p.get(8).copied().unwrap_or(0) != 0 {
                        PowerState::Charging
                    } else {
                        PowerState::Discharging
                    };
                    return true;
                }
                false
            })
            .then(|| out.clone())
        }
        JieliRcsp => {
            let dev = HidHandle::open(&info.path_wide, true, true)?;
            let mut req = [0u8; 65];
            req[1] = 0xFE;
            req[2] = 0x01; // seq
            req[3] = 0x01; // target
            req[5] = 0x02;
            req[8] = 0x02;
            req[10] = 0x01; // battery TLV
            let crc = crc16_ccitt_false(&req[1..12]);
            req[12] = (crc >> 8) as u8;
            req[13] = (crc & 0xFF) as u8;
            let olen = dev.output_len.clamp(16, 65);
            query_out_and_parse(&dev, &req[..olen], true, 5, 100, 14, |b| {
                if b[1] != 0xFE || b[2] != 0x01 {
                    return false;
                }
                let plen = u16::from_le_bytes([b[8], b[9]]) as usize;
                if 12 + plen > b.len() {
                    return false;
                }
                let calc = crc16_ccitt_false(&b[1..10 + plen]);
                let got = u16::from_be_bytes([b[10 + plen], b[11 + plen]]);
                if calc != got {
                    return false;
                }
                let mut pos = 10usize;
                let end = 10 + plen;
                while pos + 2 <= end {
                    let t = b[pos];
                    let l = b[pos + 1] as usize;
                    pos += 2;
                    if pos + l > end {
                        break;
                    }
                    if t == 0x01 && l >= 1 && b[pos] <= 100 {
                        out.battery_percent = Some(b[pos]);
                        return true;
                    }
                    pos += l;
                }
                false
            })
            .then(|| out.clone())
        }
        _ => None,
    }
}

pub fn parse_mchose_by_wireless(buf: &[u8], out: &mut RawReading) -> bool {
    if buf.len() < 6 {
        return false;
    }
    let d = if buf.len() >= 21 && buf[0] == 0x00 && buf[1] == 0x13 {
        &buf[1..]
    } else {
        buf
    };
    let base = if d.len() >= 7 && d[0] == 0x13 { 1 } else { 0 };
    if base + 6 > d.len() {
        return false;
    }
    if base == 1 && d.len() >= 20 && d[19] != 0 && d[19] != crc_sum_range(d, 0, 18) {
        return false;
    }
    let (lvl, flags) = if d[base] == 0x4A
        && d[base + 1] == 0x01
        && d[base + 2] == 0x00
        && (2..=14).contains(&d[base + 3])
    {
        (d[base + 4], d[base + 5])
    } else if d.len() >= base + 7
        && d[base] == 0x0A
        && d[base + 1] == 0x01
        && d[base + 2] == 0x00
        && d[base + 3] == 0x04
        && d[base + 4] == 0x05
    {
        (d[base + 5], d[base + 6])
    } else {
        return false;
    };
    if lvl == 0 || lvl > 100 {
        return false;
    }
    let chg = ((flags >> 4) & 0x0F) == 1;
    let full = (flags & 0x0F) == 1;
    out.battery_percent = Some(lvl);
    out.is_estimated = false;
    out.power_state = if chg && full && lvl >= 95 {
        PowerState::Full
    } else if chg {
        PowerState::Charging
    } else {
        PowerState::Discharging
    };
    true
}

pub fn parse_rongyuan_82(buf: &[u8]) -> Option<PowerState> {
    let d = if buf.len() >= 3 && matches!(buf[0], 0x00 | 0x03) && buf[1] == 0x82 {
        &buf[1..]
    } else if buf.len() >= 2 && buf[0] == 0x82 {
        buf
    } else {
        return None;
    };
    match d[1] {
        1 => Some(PowerState::Charging),
        0 => Some(PowerState::Discharging),
        _ => None,
    }
}

pub fn parse_rongyuan_f7(buf: &[u8], out: &mut RawReading) -> bool {
    if buf.len() < 7 {
        return false;
    }
    let d = if buf.len() >= 8
        && matches!(buf[0], 0x00 | 0x03)
        && ((buf[5] == 0x01 && buf[7] == 0x01)
            || (buf[1] <= 0x01 && buf[6] == 0x01 && (1..=3).contains(&buf[7])))
    {
        &buf[1..]
    } else if (buf[4] == 0x01 && buf[6] == 0x01)
        || (buf[0] <= 0x01 && buf[5] == 0x01 && (1..=3).contains(&buf[6]))
    {
        buf
    } else {
        return false;
    };
    if d.len() < 7 {
        return false;
    }
    // Legacy keyboard report (d[4]==1, d[6]==1: d[1]=pct, d[3]=charging)
    if d[4] == 0x01 && d[6] == 0x01 {
        if d[1] > 100 || d[3] > 1 || (d[1] == 0 && d[3] == 0) {
            return false;
        }
        out.kind = DeviceKind::Keyboard;
        out.battery_percent = Some(d[1]);
        out.power_state = if d[3] == 1 {
            PowerState::Charging
        } else {
            PowerState::Discharging
        };
        return true;
    }
    // RongYuan 2.4G dongle F7 status (d[0]=canRead 0/1, d[5]=canSend=1, d[6]=1 kb / 2 mouse / 3 both)
    if d[0] <= 0x01 && d[5] == 0x01 {
        if d[6] == 0x02 || (d[6] == 0x03 && d[4] == 0 && (1..=100).contains(&d[2])) {
            out.kind = DeviceKind::Mouse;
            if d[4] != 0 {
                out.asleep = true;
                out.battery_percent = ((1..=100).contains(&d[2])).then_some(d[2]);
                out.power_state = PowerState::Discharging;
                return true;
            }
            if d[2] == 0 || d[2] > 100 {
                return false;
            }
            out.battery_percent = Some(d[2]);
            out.power_state = PowerState::Discharging;
            return true;
        }
        if d[6] == 0x01 || d[6] == 0x03 {
            out.kind = DeviceKind::Keyboard;
            if d[3] != 0 {
                out.asleep = true;
                out.battery_percent = ((1..=100).contains(&d[1])).then_some(d[1]);
                out.power_state = PowerState::Discharging;
                return true;
            }
            if d[1] == 0 || d[1] > 100 {
                return false;
            }
            out.battery_percent = Some(d[1]);
            out.power_state = PowerState::Discharging;
            return true;
        }
    }
    false
}

/// Candidate protocol variants for unlisted vendor HID interfaces (mirrored from Octans `broad_scan.c`).
pub fn broad_scan_candidates(info: &HidInterfaceInfo) -> &'static [ProtoVariant] {
    let up = info.usage_page;
    let u = info.usage;
    let in_l = info.input_len;
    let out_l = info.output_len;
    let feat_l = info.feature_len;

    if up == 0xFF02 && out_l == 17 && in_l == 17 {
        &[CompxOutput17B, CompxFeature17B]
    } else if up == 0xFF02 && out_l == 20 && in_l == 20 {
        &[MchoseBy20B]
    } else if up == 0xFF02 && out_l >= 64 && in_l >= 64 {
        &[JieliRcsp, SemicoAa55]
    } else if (up == 0xFFFF || up == 0xFFA0) && feat_l >= 65 {
        &[Sinowealth65B, RongyuanF7]
    } else if up == 0xFF05 && out_l >= 64 && in_l >= 64 {
        &[Atk54L15]
    } else if up == 0xFF05 && feat_l >= 64 {
        &[VaxeeF0E]
    } else if (up == 0xFF01 || up == 0xFF0B) && out_l >= 61 && in_l >= 61 {
        &[MchoseHid4D, MchoseM7, MchoseG7, SemicoAa55]
    } else if up == 0xFF01 && feat_l >= 20 {
        &[MchoseM7]
    } else if (up == 0xFF00 || up == 0xFF90) && out_l >= 64 && in_l >= 64 {
        &[MchoseV9Hs]
    } else if up == 0xFF60 && u == 0x0061 && out_l >= 32 && in_l >= 32 {
        &[ViaRawHid]
    } else if up == 0xFF80 && out_l >= 32 && in_l >= 32 {
        &[MchoseQhwKb, AulaKbdAa]
    } else if up == 0xFF42 && out_l >= 64 && in_l >= 64 {
        &[CorsairBragi]
    } else {
        &[]
    }
}

/// Probes an unlisted vendor HID interface with a single `broad_scan_candidates` variant.
pub fn query_broad_candidate(
    variant: ProtoVariant,
    info: &HidInterfaceInfo,
    all: &[HidInterfaceInfo],
) -> Option<RawReading> {
    let kind = match variant {
        MchoseV9Hs | JieliRcsp => Headset,
        MchoseBy20B | MchoseQhwKb | AulaKbdAa | ViaRawHid | SemicoAa55 => Keyboard,
        _ => infer_kind_from_group(info, all).unwrap_or(Mouse),
    };
    let conn = if info.is_bluetooth {
        ConnectionKind::BluetoothLe
    } else {
        R24
    };
    let entry = ProtoEntry {
        brand: "HID",
        name: "Wireless Device",
        vid: info.vid,
        pid: 0xFFFF,
        usage_page: info.usage_page,
        usage: info.usage,
        iface_num: info.interface_num,
        kind,
        conn,
        variant,
    };
    let mut r = query_protocol_entry(&entry, info, all, 120)?;
    if !info.manufacturer.trim().is_empty() {
        r.brand = info.manufacturer.trim().to_string();
    }
    match r.battery_percent {
        Some(1..=100) => {
            r.source_tag = "broad_scan";
            r.protocol_label = fmt_proto_id(
                &format!("BroadScan/{}", variant_protocol_name(variant)),
                info.vid,
                info.pid,
            );
            Some(r)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gamesir_g7_pro_report10_decodes_battery_and_charging() {
        let mut frame = [0u8; 64];
        frame[0] = 0x10;
        frame[4] = 0xE0;
        frame[32] = 0; // on dongle battery
        frame[33] = 86;
        let mut r = RawReading::new(DeviceKind::Gamepad, ConnectionKind::Dongle24G, "test");
        assert!(parse_gamesir_g7_pro_frame(&frame, false, &mut r));
        assert_eq!(r.battery_percent, Some(86));
        assert_eq!(r.power_state, PowerState::Discharging);

        frame[32] = 1; // charging
        frame[33] = 84;
        assert!(parse_gamesir_g7_pro_frame(&frame, true, &mut r));
        assert_eq!(r.battery_percent, Some(84));
        assert_eq!(r.power_state, PowerState::Charging);

        frame[3] = 60; // G7Bridge 64B telemetry length check
        frame[32] = 0; // wired charge complete
        frame[33] = 100;
        assert!(parse_gamesir_g7_pro_frame(&frame, true, &mut r));
        assert_eq!(r.power_state, PowerState::Full);
    }

    #[test]
    fn razer_compx_and_playstation_frames_parse_accurately() {
        let mut compx = [0u8; 17];
        compx[0] = 0x08;
        compx[1] = 0x04;
        compx[6] = 74;
        compx[7] = 1;
        compx[8] = 0x0F;
        compx[9] = 0xDC;
        compx[16] = crc_compx(&compx);
        let mut r = RawReading::new(DeviceKind::Mouse, ConnectionKind::Dongle24G, "test");
        assert!(parse_compx(&compx, &mut r));
        assert_eq!(r.battery_percent, Some(74));
        assert_eq!(r.power_state, PowerState::Charging);

        // DualSense USB report 0x01: status=0x18 (charging=1, lvl=8 -> 85%)
        let mut ds = [0u8; 64];
        ds[0] = 0x01;
        ds[53] = 0x18;
        let mut r_ds = RawReading::new(DeviceKind::Gamepad, ConnectionKind::UsbWired, "test");
        assert!(parse_dualsense(&ds, &mut r_ds));
        assert_eq!(r_ds.battery_percent, Some(85));
        assert_eq!(r_ds.power_state, PowerState::Charging);
    }

    #[test]
    fn gamesir_g8_plus_rumble_pid_is_explicitly_rejected() {
        let info = HidInterfaceInfo {
            path_wide: vec![0],
            path: String::new(),
            group_key: "vid_3537&pid_1014".to_string(),
            vid: 0x3537,
            pid: 0x1014,
            version: 0,
            interface_num: 0,
            usage_page: 0,
            usage: 0,
            input_len: 64,
            output_len: 64,
            feature_len: 0,
            is_bluetooth: false,
            is_system_exclusive: false,
            product: "GameSir G8 Plus".to_string(),
            manufacturer: String::new(),
            serial: String::new(),
        };
        assert!(PROTOCOLS.iter().all(|p| !matches_iface(p, &info)));
    }

    #[test]
    fn mchose_by_20b_decodes_100_discharging_and_not_2_charging() {
        let mut frame = [0u8; 20];
        frame[0] = 0x13;
        frame[1] = 0x4A;
        frame[2] = 0x01;
        frame[3] = 0x00;
        frame[4] = 0x02; // payload sub-length (was previously misread as 2%!)
        frame[5] = 100; // true battery %
        frame[6] = 0x01; // low nibble = 1 (full flag asserted while unplugged), high nibble = 0 (not charging)
        frame[19] = crc_sum_range(&frame, 0, 18);

        let mut r = RawReading::new(DeviceKind::Keyboard, ConnectionKind::Dongle24G, "test");
        assert!(parse_mchose_by_wireless(&frame, &mut r));
        assert_eq!(r.battery_percent, Some(100));
        assert_eq!(r.power_state, PowerState::Discharging);

        // When charging bit (high nibble == 1) is set, state becomes Charging or Full
        frame[5] = 72;
        frame[6] = 0x10;
        frame[19] = crc_sum_range(&frame, 0, 18);
        assert!(parse_mchose_by_wireless(&frame, &mut r));
        assert_eq!(r.battery_percent, Some(72));
        assert_eq!(r.power_state, PowerState::Charging);
    }

    #[test]
    fn rongyuan_f7_decodes_mouse_and_keyboard_dongles() {
        let mut mouse_buf = [0u8; 65];
        mouse_buf[0] = 0x00; // HID report ID
        mouse_buf[1] = 0x01; // d[0] canRead
        mouse_buf[3] = 84; // d[2] mouse battery %
        mouse_buf[6] = 0x01; // d[5] canSend
        mouse_buf[7] = 0x02; // d[6] mouse active

        let mut r = RawReading::new(DeviceKind::Keyboard, ConnectionKind::Dongle24G, "test");
        assert!(parse_rongyuan_f7(&mouse_buf, &mut r));
        assert_eq!(r.kind, DeviceKind::Mouse);
        assert_eq!(r.battery_percent, Some(84));
        assert_eq!(r.power_state, PowerState::Discharging);
        assert!(!r.asleep);

        // Captured 3151:5045 sleeping frame (d[2]=98%, d[4]=0x01 asleep) should preserve % & asleep
        let mut sleep_buf = [0u8; 65];
        sleep_buf[0] = 0x00;
        sleep_buf[3] = 0x62; // d[2] = 98%
        sleep_buf[4] = 0x01; // d[3]
        sleep_buf[5] = 0x01; // d[4] mouse asleep
        sleep_buf[6] = 0x01; // d[5] canSend
        sleep_buf[7] = 0x02; // d[6] mouse
        let mut rs = RawReading::new(DeviceKind::Mouse, ConnectionKind::Dongle24G, "test");
        assert!(parse_rongyuan_f7(&sleep_buf, &mut rs));
        assert!(rs.asleep);
        assert_eq!(rs.battery_percent, Some(98));
    }

    #[test]
    fn broad_scan_candidates_selects_sinowealth_and_mchose_by() {
        let base = HidInterfaceInfo {
            path_wide: vec![0],
            path: String::new(),
            group_key: String::new(),
            vid: 0x3151,
            pid: 0x5045,
            version: 0,
            interface_num: 2,
            usage_page: 0xFFFF,
            usage: 0x0002,
            input_len: 0,
            output_len: 0,
            feature_len: 65,
            is_bluetooth: false,
            is_system_exclusive: false,
            product: "2.4G Wireless Mouse".to_string(),
            manufacturer: String::new(),
            serial: String::new(),
        };
        assert_eq!(
            broad_scan_candidates(&base),
            &[ProtoVariant::Sinowealth65B, ProtoVariant::RongyuanF7]
        );

        let kb = HidInterfaceInfo {
            vid: 0x3554,
            pid: 0xFA09,
            usage_page: 0xFF02,
            usage: 0x0002,
            input_len: 20,
            output_len: 20,
            feature_len: 0,
            ..base
        };
        assert_eq!(broad_scan_candidates(&kb), &[ProtoVariant::MchoseBy20B]);
    }

    #[test]
    fn rongyuan_82_parses_charging_status() {
        let mut chg_buf = [0u8; 65];
        chg_buf[0] = 0x00;
        chg_buf[1] = 0x82;
        chg_buf[2] = 0x01;
        assert_eq!(parse_rongyuan_82(&chg_buf), Some(PowerState::Charging));

        let mut dis_buf = [0u8; 64];
        dis_buf[0] = 0x82;
        dis_buf[1] = 0x00;
        assert_eq!(parse_rongyuan_82(&dis_buf), Some(PowerState::Discharging));

        let zeros = [0u8; 65];
        assert_eq!(parse_rongyuan_82(&zeros), None);
    }

    #[test]
    fn mchose_by_20b_decodes_unsolicited_0a_charge_and_unplug_frames() {
        let mut r = RawReading::new(DeviceKind::Keyboard, ConnectionKind::Dongle24G, "test");

        let frame_0a_unplug: [u8; 20] = [
            0x13, 0x0A, 0x01, 0x00, 0x04, 0x05, 0x64, 0x01, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x8C,
        ];
        assert!(parse_mchose_by_wireless(&frame_0a_unplug, &mut r));
        assert_eq!(r.battery_percent, Some(100));
        assert_eq!(r.power_state, PowerState::Discharging);

        let frame_0a_full: [u8; 20] = [
            0x13, 0x0A, 0x01, 0x00, 0x04, 0x05, 0x64, 0x11, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x9C,
        ];
        assert!(parse_mchose_by_wireless(&frame_0a_full, &mut r));
        assert_eq!(r.battery_percent, Some(100));
        assert_eq!(r.power_state, PowerState::Full);

        let frame_0a_charging: [u8; 20] = [
            0x13, 0x0A, 0x01, 0x00, 0x04, 0x05, 0x64, 0x10, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x9B,
        ];
        assert!(parse_mchose_by_wireless(&frame_0a_charging, &mut r));
        assert_eq!(r.battery_percent, Some(100));
        assert_eq!(r.power_state, PowerState::Charging);

        let frame_4a_charging: [u8; 20] = [
            0x13, 0x4A, 0x01, 0x00, 0x02, 0x64, 0x10, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xD4,
        ];
        assert!(parse_mchose_by_wireless(&frame_4a_charging, &mut r));
        assert_eq!(r.battery_percent, Some(100));
        assert_eq!(r.power_state, PowerState::Charging);

        let frame_4a_unplug: [u8; 20] = [
            0x13, 0x4A, 0x01, 0x00, 0x02, 0x64, 0x01, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xC5,
        ];
        assert!(parse_mchose_by_wireless(&frame_4a_unplug, &mut r));
        assert_eq!(r.battery_percent, Some(100));
        assert_eq!(r.power_state, PowerState::Discharging);
    }
}
