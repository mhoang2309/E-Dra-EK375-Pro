// Untouched hid.dll exports are forwarded to hidorig.dll (a copy of SysWOW64\hid.dll).
const FORWARD: &[&str] = &[
    "HidD_FlushQueue",
    "HidD_FreePreparsedData",
    "HidD_GetAttributes",
    "HidD_GetConfiguration",
    "HidD_GetHidGuid",
    "HidD_GetIndexedString",
    "HidD_GetManufacturerString",
    "HidD_GetMsGenreDescriptor",
    "HidD_GetNumInputBuffers",
    "HidD_GetPhysicalDescriptor",
    "HidD_GetPreparsedData",
    "HidD_GetProductString",
    "HidD_GetSerialNumberString",
    "HidD_Hello",
    "HidD_SetConfiguration",
    "HidD_SetNumInputBuffers",
    "HidP_GetButtonArray",
    "HidP_GetButtonCaps",
    "HidP_GetCaps",
    "HidP_GetData",
    "HidP_GetExtendedAttributes",
    "HidP_GetLinkCollectionNodes",
    "HidP_GetScaledUsageValue",
    "HidP_GetSpecificButtonCaps",
    "HidP_GetSpecificValueCaps",
    "HidP_GetUsageValue",
    "HidP_GetUsageValueArray",
    "HidP_GetUsages",
    "HidP_GetUsagesEx",
    "HidP_GetValueCaps",
    "HidP_GetVersionInternal",
    "HidP_InitializeReportForID",
    "HidP_MaxDataListLength",
    "HidP_MaxUsageListLength",
    "HidP_SetButtonArray",
    "HidP_SetData",
    "HidP_SetScaledUsageValue",
    "HidP_SetUsageValue",
    "HidP_SetUsageValueArray",
    "HidP_SetUsages",
    "HidP_TranslateUsagesToI8042ScanCodes",
    "HidP_UnsetUsages",
    "HidP_UsageListDifference",
];

fn main() {
    // Each export is a `jmp [FWD_TABLE + 4*i]` stub; the table is filled from
    // hidorig.dll on load (linker forwarders are not accepted by this toolchain).
    let mut asm = String::from(".intel_syntax noprefix\n.text\n");
    let mut names = String::from("pub const FORWARD: &[&str] = &[\n");
    for (i, name) in FORWARD.iter().enumerate() {
        asm.push_str(&format!(".globl stub_{name}\nstub_{name}:\n    jmp dword ptr [{{tbl}} + {}]\n", i * 4));
        names.push_str(&format!("    \"{name}\",\n"));
        println!("cargo:rustc-cdylib-link-arg=/EXPORT:{name}=stub_{name}");
    }
    names.push_str("];\n");
    let out = std::env::var("OUT_DIR").unwrap();
    std::fs::write(format!("{out}/stubs.s"), asm).unwrap();
    std::fs::write(format!("{out}/names.rs"), names).unwrap();
}
