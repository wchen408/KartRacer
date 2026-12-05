// rea decompile_all
// name: FUN_00402130
// address: 0x402130
// body: available
// range: 0x402130-0x402166 inclusive
// range: 0x402170-0x402184 inclusive
// range: 0x402188-0x4021f1 inclusive
// range: 0x4021f8-0x402205 inclusive
// range: 0x402210-0x402219 inclusive
// range: 0x402220-0x402234 inclusive
// non_contiguous: true
// provider: Ghidra 12.2 (ghidra)
// analysis_profile: aeca87655413b72cac9c25d3bdcb7fa0c9a10a560db8df8f95afd8affa2e2776
// limitations: Ghidra Program checkpoint mode is enabled (REA_GHIDRA_CHECKPOINT_DIR). Opening the same target/profile automatically restores saved analysis, names, comments and types; no separate save or restore tool is needed. Restored analysis is retained state, not a fresh discovery.; REA saves initial completed analysis and metadata changes on normal close (close_binary in MCP). A failed save retains the live session for close retry. Cancellation or process failure can lose changes after the last successful save; unfinished initial auto-analysis is not resumable.; The live project is a temporary working copy. Checkpoints persist in REA_GHIDRA_CHECKPOINT_DIR; source executables and caller-selected source projects are not modified.; Default-space addresses use lowercase 0x-prefixed hexadecimal; other address spaces use <percent-encoded-space>:0x<hex>.; Restored owned Program /Users/t/.gemini/antigravity/scratch/kartrider-rs/re_evidence/ghidra_cache/c5e5d4f4f298623950e8ad2f5a31cb0c2a2eae1631f1ed8c47025f53941e4242/program-d8b682ea-d515-4964-b0e2-19e54aee4e2c.gzf (SHA-256 3b70dcbebd0b2eab75b823ec14ed257289c19e5a665f7cab22dc1117af74c8bb); auto-analysis was not rerun.; macOS sessions require a matching executable Ghidra native decompiler; REA checks for it but does not build native components or change Gatekeeper quarantine state.; Known provider defect ghidra-9996 (jump-table-flow-references-omitted): Ghidra 12.2 can omit jump-table flow references and emit incorrect decompiler output for clang -O0 x86-64 switches whose case labels start above zero. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/9996 is closed by c93917a622211349998f641de54cfdbe0e0e5bee, milestone 12.2.1, which is not yet released. This limitation is recorded for parsed 12.2 releases whose patch is below 12.2.1, including a zero patch and a suffix, and clears on 12.2.1. REA's verified switch lane compiles with -O2 and does not cover this shape.; Known provider defect ghidra-10154 (jump-table-unrecovered-function-truncated): Ghidra 12.2 leaves an aarch64 switch unrecovered when it is a byte-offset bounded by and-0xff. The function body stops at the indirect branch. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/10154 is open and names a Swift -O swift-enum switch; it has no fix commit and no milestone. REA reproduced the unrecovered jump table on the exact 12.2 build with an AArch64 ELF object of that instruction shape. A compare-bounded byte table still recovers. This record stays on every admitted build until a release is known to clear it.; Pseudocode is Ghidra decompiler output, not original source and not text-equivalent to Hopper output.; External functions and functions without an analyzable body return null; other decompiler failures remain explicit.
// pseudocode: provider-specific; not original source


undefined4 __cdecl FUN_00402130(undefined4 param_1,uint param_2)

{
  void *pvVar1;
  void *_Memory;
  
  if (param_2 == 2) {
    FUN_00402240();
    return 1;
  }
  if (param_2 < 3) {
    if (param_2 == 0) {
      if (DAT_0043b060 != 0) {
        FUN_00401f80();
      }
      if (DAT_0043b060 == 1) {
        DAT_0043b060 = 1;
        _Memory = DAT_0043b05c;
        while (_Memory != (void *)0x0) {
          pvVar1 = *(void **)((int)_Memory + 8);
          free(_Memory);
          _Memory = pvVar1;
        }
        DAT_0043b05c = (void *)0x0;
        DAT_0043b060 = 0;
        DeleteCriticalSection((LPCRITICAL_SECTION)&DAT_0043b064);
      }
    }
    else {
      if (DAT_0043b060 == 0) {
        InitializeCriticalSection((LPCRITICAL_SECTION)&DAT_0043b064);
      }
      DAT_0043b060 = 1;
    }
  }
  else if ((param_2 == 3) && (DAT_0043b060 != 0)) {
    FUN_00401f80();
  }
  return 1;
}

