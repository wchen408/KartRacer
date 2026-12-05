// rea decompile_all
// name: FUN_00413920
// address: 0x413920
// body: available
// range: 0x413920-0x4139e9 inclusive
// range: 0x4139f0-0x4139f3 inclusive
// range: 0x4139f8-0x4139fe inclusive
// non_contiguous: true
// provider: Ghidra 12.2 (ghidra)
// analysis_profile: aeca87655413b72cac9c25d3bdcb7fa0c9a10a560db8df8f95afd8affa2e2776
// limitations: Ghidra Program checkpoint mode is enabled (REA_GHIDRA_CHECKPOINT_DIR). Opening the same target/profile automatically restores saved analysis, names, comments and types; no separate save or restore tool is needed. Restored analysis is retained state, not a fresh discovery.; REA saves initial completed analysis and metadata changes on normal close (close_binary in MCP). A failed save retains the live session for close retry. Cancellation or process failure can lose changes after the last successful save; unfinished initial auto-analysis is not resumable.; The live project is a temporary working copy. Checkpoints persist in REA_GHIDRA_CHECKPOINT_DIR; source executables and caller-selected source projects are not modified.; Default-space addresses use lowercase 0x-prefixed hexadecimal; other address spaces use <percent-encoded-space>:0x<hex>.; Restored owned Program /Users/t/.gemini/antigravity/scratch/kartrider-rs/re_evidence/ghidra_cache/c5e5d4f4f298623950e8ad2f5a31cb0c2a2eae1631f1ed8c47025f53941e4242/program-d8b682ea-d515-4964-b0e2-19e54aee4e2c.gzf (SHA-256 3b70dcbebd0b2eab75b823ec14ed257289c19e5a665f7cab22dc1117af74c8bb); auto-analysis was not rerun.; macOS sessions require a matching executable Ghidra native decompiler; REA checks for it but does not build native components or change Gatekeeper quarantine state.; Known provider defect ghidra-9996 (jump-table-flow-references-omitted): Ghidra 12.2 can omit jump-table flow references and emit incorrect decompiler output for clang -O0 x86-64 switches whose case labels start above zero. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/9996 is closed by c93917a622211349998f641de54cfdbe0e0e5bee, milestone 12.2.1, which is not yet released. This limitation is recorded for parsed 12.2 releases whose patch is below 12.2.1, including a zero patch and a suffix, and clears on 12.2.1. REA's verified switch lane compiles with -O2 and does not cover this shape.; Known provider defect ghidra-10154 (jump-table-unrecovered-function-truncated): Ghidra 12.2 leaves an aarch64 switch unrecovered when it is a byte-offset bounded by and-0xff. The function body stops at the indirect branch. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/10154 is open and names a Swift -O swift-enum switch; it has no fix commit and no milestone. REA reproduced the unrecovered jump table on the exact 12.2 build with an AArch64 ELF object of that instruction shape. A compare-bounded byte table still recovers. This record stays on every admitted build until a release is known to clear it.; Pseudocode is Ghidra decompiler output, not original source and not text-equivalent to Hopper output.; External functions and functions without an analyzable body return null; other decompiler failures remain explicit.
// pseudocode: provider-specific; not original source


void __cdecl FUN_00413920(int *param_1,undefined4 param_2,undefined2 param_3)

{
  uint uVar1;
  uint _NewSize;
  void *pvVar2;
  int iVar3;
  
  FUN_00413ee0(param_1,(char)((uint)param_2 >> 0x18));
  FUN_00413ee0(param_1,(char)((uint)param_2 >> 0x10));
  FUN_00413ee0(param_1,(char)((uint)param_2 >> 8));
  FUN_00413ee0(param_1,(char)param_2);
  iVar3 = param_1[1];
  _NewSize = param_1[2];
  uVar1 = iVar3 + 2;
  if (_NewSize < uVar1) {
    do {
      if (_NewSize == 0) {
        if (uVar1 < 0x41) {
          _NewSize = 0x40;
          break;
        }
        _NewSize = 0x80;
        if (uVar1 < 0x81) break;
      }
      _NewSize = _NewSize * 2;
    } while (_NewSize < uVar1);
    param_1[2] = _NewSize;
    pvVar2 = realloc((void *)*param_1,_NewSize);
    iVar3 = param_1[1];
    *param_1 = (int)pvVar2;
  }
  else {
    pvVar2 = (void *)*param_1;
  }
  param_1[1] = iVar3 + 1;
  *(undefined1 *)((int)pvVar2 + iVar3) = (undefined1)param_3;
  iVar3 = param_1[1];
  param_1[1] = iVar3 + 1;
  *(char *)(*param_1 + iVar3) = (char)((ushort)param_3 >> 8);
  return;
}

