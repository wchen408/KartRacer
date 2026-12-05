// rea decompile_all
// name: FUN_00413510
// address: 0x413510
// body: available
// range: 0x413510-0x4137b6 inclusive
// non_contiguous: false
// provider: Ghidra 12.2 (ghidra)
// analysis_profile: aeca87655413b72cac9c25d3bdcb7fa0c9a10a560db8df8f95afd8affa2e2776
// limitations: Ghidra Program checkpoint mode is enabled (REA_GHIDRA_CHECKPOINT_DIR). Opening the same target/profile automatically restores saved analysis, names, comments and types; no separate save or restore tool is needed. Restored analysis is retained state, not a fresh discovery.; REA saves initial completed analysis and metadata changes on normal close (close_binary in MCP). A failed save retains the live session for close retry. Cancellation or process failure can lose changes after the last successful save; unfinished initial auto-analysis is not resumable.; The live project is a temporary working copy. Checkpoints persist in REA_GHIDRA_CHECKPOINT_DIR; source executables and caller-selected source projects are not modified.; Default-space addresses use lowercase 0x-prefixed hexadecimal; other address spaces use <percent-encoded-space>:0x<hex>.; Restored owned Program /Users/t/.gemini/antigravity/scratch/kartrider-rs/re_evidence/ghidra_cache/c5e5d4f4f298623950e8ad2f5a31cb0c2a2eae1631f1ed8c47025f53941e4242/program-d8b682ea-d515-4964-b0e2-19e54aee4e2c.gzf (SHA-256 3b70dcbebd0b2eab75b823ec14ed257289c19e5a665f7cab22dc1117af74c8bb); auto-analysis was not rerun.; macOS sessions require a matching executable Ghidra native decompiler; REA checks for it but does not build native components or change Gatekeeper quarantine state.; Known provider defect ghidra-9996 (jump-table-flow-references-omitted): Ghidra 12.2 can omit jump-table flow references and emit incorrect decompiler output for clang -O0 x86-64 switches whose case labels start above zero. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/9996 is closed by c93917a622211349998f641de54cfdbe0e0e5bee, milestone 12.2.1, which is not yet released. This limitation is recorded for parsed 12.2 releases whose patch is below 12.2.1, including a zero patch and a suffix, and clears on 12.2.1. REA's verified switch lane compiles with -O2 and does not cover this shape.; Known provider defect ghidra-10154 (jump-table-unrecovered-function-truncated): Ghidra 12.2 leaves an aarch64 switch unrecovered when it is a byte-offset bounded by and-0xff. The function body stops at the indirect branch. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/10154 is open and names a Swift -O swift-enum switch; it has no fix commit and no milestone. REA reproduced the unrecovered jump table on the exact 12.2 build with an AArch64 ELF object of that instruction shape. A compare-bounded byte table still recovers. This record stays on every admitted build until a release is known to clear it.; Pseudocode is Ghidra decompiler output, not original source and not text-equivalent to Hopper output.; External functions and functions without an analyzable body return null; other decompiler failures remain explicit.
// pseudocode: provider-specific; not original source


void FUN_00413510(void)

{
  int local_10 [3];
  
  FUN_00413ca0(local_10,(byte *)"PrGetRider");
  FUN_00413ee0(local_10,1);
  FUN_00413f60(local_10,(short *)&DAT_00417604);
  FUN_00413b50(local_10,0);
  FUN_00413b50(local_10,0);
  FUN_00413ee0(local_10,4);
  FUN_00413b50(local_10,0);
  FUN_00413b50(local_10,0);
  FUN_00413b50(local_10,0);
  FUN_00413b50(local_10,0);
  FUN_00413b50(local_10,0);
  FUN_00413b50(local_10,0);
  FUN_00413b50(local_10,DAT_00417684);
  FUN_00413b50(local_10,DAT_00417686);
  FUN_00413b50(local_10,0);
  FUN_00413b50(local_10,DAT_0041730c);
  FUN_00413b50(local_10,DAT_0041730e);
  FUN_00413b50(local_10,DAT_00417310);
  FUN_00413b50(local_10,DAT_00417312);
  FUN_00413b50(local_10,DAT_00417314);
  FUN_00413b50(local_10,DAT_00417316);
  FUN_00413b50(local_10,0);
  FUN_00413b50(local_10,DAT_00417318);
  FUN_00413b50(local_10,0);
  FUN_00413b50(local_10,DAT_0041731a);
  FUN_00413b50(local_10,0);
  FUN_00413b50(local_10,DAT_0041731c);
  FUN_00413b50(local_10,0);
  FUN_00413b50(local_10,DAT_0041731e);
  FUN_00413b50(local_10,DAT_00417322);
  FUN_00413b50(local_10,DAT_00417324);
  FUN_00413b50(local_10,0);
  FUN_00413b50(local_10,DAT_00417326);
  FUN_00413b50(local_10,DAT_00417328);
  FUN_00413f60(local_10,(short *)&DAT_004185c0);
  FUN_00413e20(local_10,DAT_00417688);
  FUN_00413be0(local_10,DAT_0041768c);
  FUN_00413a30(local_10,
               "00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 0000 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 F9 8B 32 00 04 00 00 000C 84 BD 82 DE 7A 80 62 1F 10 03 10 00 00 08 2B C9 18 0F 06 00 00 00 6700 7A 00 62 00 35 00 30 00 30 00 00 00 00 00 00 00 00 00 00 EC 00 00 0050 08 84 58 00 00 5F 00 00 01 B8 0B 00 00 01 00 00 00 00 00 00 00 00 0002 00 C4 00 00 01 34 00 00 00 03 00 5C 00 00 01 B8 0B 00 00 04 00 00 0000 00 00 00 00 00 05 00 00 00 00 00 00 00 00 00 06 00 00 00 00 00 00 0000 00 07 00 00 00 00 00 00 00 00 00 08 00 00 00 00 00 00 00 00 00 09 0000 00 00 00 00 00 00 00 70 A4 70 A4 FF 00 00 00 00 00 00 00 00 00 00 0000 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 08 00 00 00 E1 01 01 0300 00 70 A4 00 00 00 00 E1 01 02 03 00 00 00 00 00 00 00 00 E0 01 01 0300 00 00 00 00 00 00 00 E0 01 02 03 00 00 00 00 00 00 00 00 E0 01 03 0300 00 00 00 00 00 00 00 E0 01 04 03 00 00 00 00 00 00 00 00 E0 01 05 0300 00 00 00 00 00 00 00"
              );
  FUN_004148a0(local_10);
  return;
}

