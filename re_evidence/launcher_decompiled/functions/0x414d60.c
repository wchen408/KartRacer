// rea decompile_all
// name: FUN_00414d60
// address: 0x414d60
// body: available
// range: 0x414d60-0x414e6d inclusive
// range: 0x414e70-0x414efe inclusive
// range: 0x414f00-0x414f98 inclusive
// range: 0x414fa0-0x415030 inclusive
// range: 0x415038-0x41504c inclusive
// range: 0x415050-0x4150d1 inclusive
// range: 0x4150d8-0x415124 inclusive
// range: 0x415128-0x415136 inclusive
// non_contiguous: true
// provider: Ghidra 12.2 (ghidra)
// analysis_profile: aeca87655413b72cac9c25d3bdcb7fa0c9a10a560db8df8f95afd8affa2e2776
// limitations: Ghidra Program checkpoint mode is enabled (REA_GHIDRA_CHECKPOINT_DIR). Opening the same target/profile automatically restores saved analysis, names, comments and types; no separate save or restore tool is needed. Restored analysis is retained state, not a fresh discovery.; REA saves initial completed analysis and metadata changes on normal close (close_binary in MCP). A failed save retains the live session for close retry. Cancellation or process failure can lose changes after the last successful save; unfinished initial auto-analysis is not resumable.; The live project is a temporary working copy. Checkpoints persist in REA_GHIDRA_CHECKPOINT_DIR; source executables and caller-selected source projects are not modified.; Default-space addresses use lowercase 0x-prefixed hexadecimal; other address spaces use <percent-encoded-space>:0x<hex>.; Ghidra Listing reports a terminal call at 0x414e69 to 0x414840 FUN_00414840 (external=false, thunk=false, hasNoReturn=false); fallthrough is excluded by Ghidra's flow model. The reason for the terminal flow is not established by this observation.; Restored owned Program /Users/t/.gemini/antigravity/scratch/kartrider-rs/re_evidence/ghidra_cache/c5e5d4f4f298623950e8ad2f5a31cb0c2a2eae1631f1ed8c47025f53941e4242/program-d8b682ea-d515-4964-b0e2-19e54aee4e2c.gzf (SHA-256 3b70dcbebd0b2eab75b823ec14ed257289c19e5a665f7cab22dc1117af74c8bb); auto-analysis was not rerun.; macOS sessions require a matching executable Ghidra native decompiler; REA checks for it but does not build native components or change Gatekeeper quarantine state.; Known provider defect ghidra-9996 (jump-table-flow-references-omitted): Ghidra 12.2 can omit jump-table flow references and emit incorrect decompiler output for clang -O0 x86-64 switches whose case labels start above zero. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/9996 is closed by c93917a622211349998f641de54cfdbe0e0e5bee, milestone 12.2.1, which is not yet released. This limitation is recorded for parsed 12.2 releases whose patch is below 12.2.1, including a zero patch and a suffix, and clears on 12.2.1. REA's verified switch lane compiles with -O2 and does not cover this shape.; Known provider defect ghidra-10154 (jump-table-unrecovered-function-truncated): Ghidra 12.2 leaves an aarch64 switch unrecovered when it is a byte-offset bounded by and-0xff. The function body stops at the indirect branch. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/10154 is open and names a Swift -O swift-enum switch; it has no fix commit and no milestone. REA reproduced the unrecovered jump table on the exact 12.2 build with an AArch64 ELF object of that instruction shape. A compare-bounded byte table still recovers. This record stays on every admitted build until a release is known to clear it.; Pseudocode is Ghidra decompiler output, not original source and not text-equivalent to Hopper output.; External functions and functions without an analyzable body return null; other decompiler failures remain explicit.
// pseudocode: provider-specific; not original source


/* WARNING: Globals starting with '_' overlap smaller symbols at the same address */

void FUN_00414d60(void)

{
  byte *pbVar1;
  int iVar2;
  undefined2 in_stack_fffffff0;
  int aiStack_c [2];
  
  if (DAT_00417840 < 5) {
    if (DAT_00417840 < 3) {
      if (DAT_00417840 == 2) {
        DAT_00417800 = 0x3d50e560;
        DAT_00417804 = 0x443b8000;
        _DAT_0041782c = 0x44a8c000;
        _DAT_00417830 = 0x44a8c000;
        DAT_00417808 = 0x43e10000;
        DAT_0041780c = 0x44070000;
        DAT_00417810 = 0x43a28000;
        _DAT_00417814 = 0x3f400000;
        _DAT_00417818 = 0x44898000;
        _DAT_0041781c = 0x3ca3d70a;
        _DAT_00417820 = 0x44d48000;
        _DAT_00417824 = 0x3b9374bc;
        _DAT_00417828 = 0x3bc49ba6;
        puts("L3 speed");
      }
      else {
        DAT_00417800 = 0xbc23d70a;
        DAT_00417804 = 0xc3160000;
        _DAT_0041782c = 0x43e10000;
        DAT_00417808 = 0xc3610000;
        DAT_0041780c = 0xc3870000;
        DAT_00417810 = 0xc3570000;
        _DAT_00417814 = 0xbe800000;
        _DAT_00417818 = 0xc2c80000;
        _DAT_0041781c = 0x3ca3d70a;
        _DAT_00417820 = 0x442f0000;
        _DAT_00417824 = 0x3b9374bc;
        _DAT_00417828 = 0x3bc49ba6;
        _DAT_00417830 = 0x43e10000;
        puts("rookie speed");
      }
    }
    else {
      DAT_00417800 = 0xbbe56042;
      DAT_00417804 = 0x43af0000;
      _DAT_00417818 = 0x44480000;
      _DAT_00417820 = 0x44480000;
      DAT_00417808 = 0x43bb8000;
      DAT_0041780c = 0x43a50000;
      _DAT_0041782c = 0x43c80000;
      _DAT_00417830 = 0x43c80000;
      DAT_00417810 = 0x43430000;
      _DAT_00417814 = 0x3f11eb85;
      _DAT_0041781c = 0x3ca3d70a;
      _DAT_00417824 = 0x3b9374bc;
      _DAT_00417828 = 0x3bc49ba6;
      puts("L2");
    }
  }
  else {
    if (DAT_00417840 != 5) {
      FUN_00414840();
      puts("no such speed value.");
      return;
    }
    DAT_00417800 = 0x3d50e560;
    DAT_00417804 = 0x443b8000;
    _DAT_0041782c = 0x44a8c000;
    _DAT_00417830 = 0x44a8c000;
    DAT_00417808 = 0x43e10000;
    DAT_0041780c = 0x44070000;
    DAT_00417810 = 0x43a28000;
    _DAT_00417814 = 0x3f400000;
    _DAT_00417818 = 0x44898000;
    _DAT_0041781c = 0x3ca3d70a;
    _DAT_00417820 = 0x44d48000;
    _DAT_00417824 = 0x3b9374bc;
    _DAT_00417828 = 0x3bc49ba6;
    puts("PRO speed");
  }
  iVar2 = (int)DAT_00417842;
  if ((DAT_00417842 < 0) || (1000 < iVar2)) {
LAB_00414e66:
    FUN_00414840();
    return;
  }
  pbVar1 = &DAT_0041a640 + iVar2 * 0x84;
  FUN_004053c0((byte *)"SpeedType: %u, Kart_id: %d\n",
               (float10)CONCAT28(in_stack_fffffff0,CONCAT44(iVar2,(uint)DAT_00417840)));
  if (DAT_00417308 == '\x01') {
    FUN_00413ca0(aiStack_c + -1,(byte *)"PrKartSpec");
    FUN_00413ee0(aiStack_c + -1,1);
    FUN_004154b0(1,pbVar1);
    FUN_004148a0(aiStack_c + -1);
  }
  else {
    if (DAT_00417308 != '\x03') goto LAB_00414e66;
    FUN_00413ca0(aiStack_c + -1,(byte *)"PrStartTimeAttack");
    FUN_00413ee0(aiStack_c + -1,1);
    if (DAT_00417848 == '\0') {
      FUN_004154b0(0,pbVar1);
    }
    else {
      FUN_004154b0(1,pbVar1);
      FUN_00413be0(aiStack_c + -1,0);
      FUN_00413be0(aiStack_c + -1,0);
    }
    FUN_004148a0(aiStack_c + -1);
  }
  return;
}

