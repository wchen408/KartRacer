// rea decompile_all
// name: FUN_00415140
// address: 0x415140
// body: available
// range: 0x415140-0x415268 inclusive
// non_contiguous: false
// provider: Ghidra 12.2 (ghidra)
// analysis_profile: aeca87655413b72cac9c25d3bdcb7fa0c9a10a560db8df8f95afd8affa2e2776
// limitations: Ghidra Program checkpoint mode is enabled (REA_GHIDRA_CHECKPOINT_DIR). Opening the same target/profile automatically restores saved analysis, names, comments and types; no separate save or restore tool is needed. Restored analysis is retained state, not a fresh discovery.; REA saves initial completed analysis and metadata changes on normal close (close_binary in MCP). A failed save retains the live session for close retry. Cancellation or process failure can lose changes after the last successful save; unfinished initial auto-analysis is not resumable.; The live project is a temporary working copy. Checkpoints persist in REA_GHIDRA_CHECKPOINT_DIR; source executables and caller-selected source projects are not modified.; Default-space addresses use lowercase 0x-prefixed hexadecimal; other address spaces use <percent-encoded-space>:0x<hex>.; Restored owned Program /Users/t/.gemini/antigravity/scratch/kartrider-rs/re_evidence/ghidra_cache/c5e5d4f4f298623950e8ad2f5a31cb0c2a2eae1631f1ed8c47025f53941e4242/program-d8b682ea-d515-4964-b0e2-19e54aee4e2c.gzf (SHA-256 3b70dcbebd0b2eab75b823ec14ed257289c19e5a665f7cab22dc1117af74c8bb); auto-analysis was not rerun.; macOS sessions require a matching executable Ghidra native decompiler; REA checks for it but does not build native components or change Gatekeeper quarantine state.; Known provider defect ghidra-9996 (jump-table-flow-references-omitted): Ghidra 12.2 can omit jump-table flow references and emit incorrect decompiler output for clang -O0 x86-64 switches whose case labels start above zero. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/9996 is closed by c93917a622211349998f641de54cfdbe0e0e5bee, milestone 12.2.1, which is not yet released. This limitation is recorded for parsed 12.2 releases whose patch is below 12.2.1, including a zero patch and a suffix, and clears on 12.2.1. REA's verified switch lane compiles with -O2 and does not cover this shape.; Known provider defect ghidra-10154 (jump-table-unrecovered-function-truncated): Ghidra 12.2 leaves an aarch64 switch unrecovered when it is a byte-offset bounded by and-0xff. The function body stops at the indirect branch. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/10154 is open and names a Swift -O swift-enum switch; it has no fix commit and no milestone. REA reproduced the unrecovered jump table on the exact 12.2 build with an AArch64 ELF object of that instruction shape. A compare-bounded byte table still recovers. This record stays on every admitted build until a release is known to clear it.; Pseudocode is Ghidra decompiler output, not original source and not text-equivalent to Hopper output.; External functions and functions without an analyzable body return null; other decompiler failures remain explicit.
// pseudocode: provider-specific; not original source


void __fastcall FUN_00415140(short *param_1,undefined4 param_2)

{
  FILE *pFVar1;
  size_t sVar2;
  int iVar3;
  undefined *puVar4;
  char local_134 [32];
  char local_114 [259];
  undefined1 local_11;
  
  puVar4 = &DAT_00419893;
  _snprintf(local_114,0x104,"%s%s%s");
  local_11 = 0;
  pFVar1 = fopen(local_114,"rb");
  if (pFVar1 != (FILE *)0x0) {
    sVar2 = fread(local_134,1,0x1f,pFVar1);
    fclose(pFVar1);
    local_134[sVar2] = '\0';
    if (-1 < (int)sVar2) {
      iVar3 = atoi(local_134);
      *param_1 = (short)iVar3;
      return;
    }
  }
  _snprintf(local_134,0x20,"%d",(int)*param_1,param_2,puVar4);
  pFVar1 = fopen(local_114,"wb");
  if (pFVar1 == (FILE *)0x0) {
    return;
  }
  sVar2 = strlen(local_134);
  fwrite(local_134,1,sVar2,pFVar1);
  fclose(pFVar1);
  return;
}

