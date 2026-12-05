// rea decompile_all
// name: FUN_004018b0
// address: 0x4018b0
// body: available
// range: 0x4018b0-0x4018ca inclusive
// range: 0x4018d0-0x401957 inclusive
// range: 0x401960-0x401a8e inclusive
// range: 0x401a90-0x401afe inclusive
// range: 0x401b00-0x401b48 inclusive
// range: 0x401b50-0x401b6b inclusive
// range: 0x401b70-0x401b78 inclusive
// range: 0x401b80-0x401bc9 inclusive
// non_contiguous: true
// provider: Ghidra 12.2 (ghidra)
// analysis_profile: aeca87655413b72cac9c25d3bdcb7fa0c9a10a560db8df8f95afd8affa2e2776
// limitations: Ghidra Program checkpoint mode is enabled (REA_GHIDRA_CHECKPOINT_DIR). Opening the same target/profile automatically restores saved analysis, names, comments and types; no separate save or restore tool is needed. Restored analysis is retained state, not a fresh discovery.; REA saves initial completed analysis and metadata changes on normal close (close_binary in MCP). A failed save retains the live session for close retry. Cancellation or process failure can lose changes after the last successful save; unfinished initial auto-analysis is not resumable.; The live project is a temporary working copy. Checkpoints persist in REA_GHIDRA_CHECKPOINT_DIR; source executables and caller-selected source projects are not modified.; Default-space addresses use lowercase 0x-prefixed hexadecimal; other address spaces use <percent-encoded-space>:0x<hex>.; A terminal call in this function targets a callee that Ghidra's Non-Returning Functions - Discovered analyzer inferred cannot return, so Ghidra excluded that call's fall-through from the analyzed body and from the pseudocode and facts derived from it. If the callee returns, code reachable only through that fall-through is missing from this result. To compare, analyze a fresh import with REA_GHIDRA_DISABLED_ANALYZERS='Non-Returning Functions - Discovered'.; Ghidra Listing reports a terminal call at 0x401b67 to 0x401700 FUN_00401700 (external=false, thunk=false, hasNoReturn=true); fallthrough is excluded by Ghidra's flow model. Ghidra's Non-Returning Functions - Discovered analyzer bookmarked this callee as a non-returning function it found; the flag is an analysis inference, not an independent verification that the callee cannot return.; Ghidra Listing reports a terminal call at 0x401bb5 to 0x401700 FUN_00401700 (external=false, thunk=false, hasNoReturn=true); fallthrough is excluded by Ghidra's flow model. Ghidra's Non-Returning Functions - Discovered analyzer bookmarked this callee as a non-returning function it found; the flag is an analysis inference, not an independent verification that the callee cannot return.; Ghidra Listing reports a terminal call at 0x401bc5 to 0x401700 FUN_00401700 (external=false, thunk=false, hasNoReturn=true); fallthrough is excluded by Ghidra's flow model. Ghidra's Non-Returning Functions - Discovered analyzer bookmarked this callee as a non-returning function it found; the flag is an analysis inference, not an independent verification that the callee cannot return.; Restored owned Program /Users/t/.gemini/antigravity/scratch/kartrider-rs/re_evidence/ghidra_cache/c5e5d4f4f298623950e8ad2f5a31cb0c2a2eae1631f1ed8c47025f53941e4242/program-d8b682ea-d515-4964-b0e2-19e54aee4e2c.gzf (SHA-256 3b70dcbebd0b2eab75b823ec14ed257289c19e5a665f7cab22dc1117af74c8bb); auto-analysis was not rerun.; macOS sessions require a matching executable Ghidra native decompiler; REA checks for it but does not build native components or change Gatekeeper quarantine state.; Known provider defect ghidra-9996 (jump-table-flow-references-omitted): Ghidra 12.2 can omit jump-table flow references and emit incorrect decompiler output for clang -O0 x86-64 switches whose case labels start above zero. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/9996 is closed by c93917a622211349998f641de54cfdbe0e0e5bee, milestone 12.2.1, which is not yet released. This limitation is recorded for parsed 12.2 releases whose patch is below 12.2.1, including a zero patch and a suffix, and clears on 12.2.1. REA's verified switch lane compiles with -O2 and does not cover this shape.; Known provider defect ghidra-10154 (jump-table-unrecovered-function-truncated): Ghidra 12.2 leaves an aarch64 switch unrecovered when it is a byte-offset bounded by and-0xff. The function body stops at the indirect branch. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/10154 is open and names a Swift -O swift-enum switch; it has no fix commit and no milestone. REA reproduced the unrecovered jump
// limitations_truncated: true; decompile-index.json keeps the complete list
// pseudocode: provider-specific; not original source


/* WARNING: Unable to track spacebase fully for stack */
/* WARNING: Removing unreachable block (ram,0x00401b86) */
/* WARNING: Removing unreachable block (ram,0x00401a90) */
/* WARNING: Removing unreachable block (ram,0x00401915) */
/* WARNING: Removing unreachable block (ram,0x0040191e) */
/* WARNING: Removing unreachable block (ram,0x00401923) */
/* WARNING: Removing unreachable block (ram,0x0040192d) */
/* WARNING: Removing unreachable block (ram,0x00401a9a) */
/* WARNING: Removing unreachable block (ram,0x00401aa8) */
/* WARNING: Removing unreachable block (ram,0x00401aad) */
/* WARNING: Removing unreachable block (ram,0x00401abc) */
/* WARNING: Removing unreachable block (ram,0x00401ac0) */
/* WARNING: Removing unreachable block (ram,0x00401afa) */
/* WARNING: Removing unreachable block (ram,0x00401b99) */
/* WARNING: Removing unreachable block (ram,0x00401938) */
/* WARNING: Removing unreachable block (ram,0x00401bba) */
/* WARNING: Removing unreachable block (ram,0x00401944) */
/* WARNING: Removing unreachable block (ram,0x00401953) */
/* WARNING: Removing unreachable block (ram,0x004019c1) */
/* WARNING: Removing unreachable block (ram,0x00401b00) */
/* WARNING: Removing unreachable block (ram,0x00401b80) */
/* WARNING: Removing unreachable block (ram,0x00401b0c) */
/* WARNING: Removing unreachable block (ram,0x00401b15) */
/* WARNING: Removing unreachable block (ram,0x00401b1f) */
/* WARNING: Removing unreachable block (ram,0x00401b26) */
/* WARNING: Removing unreachable block (ram,0x004019e5) */
/* WARNING: Removing unreachable block (ram,0x004019ee) */
/* WARNING: Removing unreachable block (ram,0x00401a22) */
/* WARNING: Removing unreachable block (ram,0x00401960) */
/* WARNING: Removing unreachable block (ram,0x00401ba3) */
/* WARNING: Removing unreachable block (ram,0x00401969) */
/* WARNING: Removing unreachable block (ram,0x00401b70) */
/* WARNING: Removing unreachable block (ram,0x00401978) */
/* WARNING: Removing unreachable block (ram,0x00401981) */
/* WARNING: Removing unreachable block (ram,0x0040198f) */
/* WARNING: Removing unreachable block (ram,0x00401b50) */
/* WARNING: Removing unreachable block (ram,0x00401998) */
/* WARNING: Removing unreachable block (ram,0x004019b6) */
/* WARNING: Removing unreachable block (ram,0x00401a30) */
/* WARNING: Removing unreachable block (ram,0x00401a40) */
/* WARNING: Removing unreachable block (ram,0x00401a50) */
/* WARNING: Removing unreachable block (ram,0x00401a62) */
/* WARNING: Removing unreachable block (ram,0x00401a7c) */
/* WARNING: Removing unreachable block (ram,0x00401a87) */

void FUN_004018b0(void)

{
  uint uVar1;
  undefined4 in_stack_ffffffd4;
  undefined1 auStack_28 [24];
  
  if (DAT_0043b044 == 0) {
    DAT_0043b044 = 1;
    FUN_00402440();
    uVar1 = FUN_004026a0(in_stack_ffffffd4);
    DAT_0043b048 = 0;
    DAT_0043b04c = (uint)(auStack_28 + (0x1f - uVar1)) & 0xfffffff0;
  }
  return;
}

