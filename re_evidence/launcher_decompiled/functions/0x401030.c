// rea decompile_all
// name: FUN_00401030
// address: 0x401030
// body: available
// range: 0x401030-0x40104e inclusive
// range: 0x401050-0x40112b inclusive
// range: 0x401130-0x401146 inclusive
// range: 0x401150-0x40115d inclusive
// range: 0x401160-0x401325 inclusive
// range: 0x401330-0x401390 inclusive
// range: 0x401398-0x401441 inclusive
// non_contiguous: true
// provider: Ghidra 12.2 (ghidra)
// analysis_profile: aeca87655413b72cac9c25d3bdcb7fa0c9a10a560db8df8f95afd8affa2e2776
// limitations: Ghidra Program checkpoint mode is enabled (REA_GHIDRA_CHECKPOINT_DIR). Opening the same target/profile automatically restores saved analysis, names, comments and types; no separate save or restore tool is needed. Restored analysis is retained state, not a fresh discovery.; REA saves initial completed analysis and metadata changes on normal close (close_binary in MCP). A failed save retains the live session for close retry. Cancellation or process failure can lose changes after the last successful save; unfinished initial auto-analysis is not resumable.; The live project is a temporary working copy. Checkpoints persist in REA_GHIDRA_CHECKPOINT_DIR; source executables and caller-selected source projects are not modified.; Default-space addresses use lowercase 0x-prefixed hexadecimal; other address spaces use <percent-encoded-space>:0x<hex>.; Ghidra Listing reports a terminal call at 0x401420 to 0x411048 MSVCRT.DLL::exit (external=false, thunk=true, hasNoReturn=true); fallthrough is excluded by Ghidra's flow model. This records Ghidra's FunctionManager flag, not an independent verification that the callee cannot return.; Ghidra Listing reports a terminal call at 0x40143d to 0x411028 MSVCRT.DLL::abort (external=false, thunk=true, hasNoReturn=true); fallthrough is excluded by Ghidra's flow model. This records Ghidra's FunctionManager flag, not an independent verification that the callee cannot return.; Restored owned Program /Users/t/.gemini/antigravity/scratch/kartrider-rs/re_evidence/ghidra_cache/c5e5d4f4f298623950e8ad2f5a31cb0c2a2eae1631f1ed8c47025f53941e4242/program-d8b682ea-d515-4964-b0e2-19e54aee4e2c.gzf (SHA-256 3b70dcbebd0b2eab75b823ec14ed257289c19e5a665f7cab22dc1117af74c8bb); auto-analysis was not rerun.; macOS sessions require a matching executable Ghidra native decompiler; REA checks for it but does not build native components or change Gatekeeper quarantine state.; Known provider defect ghidra-9996 (jump-table-flow-references-omitted): Ghidra 12.2 can omit jump-table flow references and emit incorrect decompiler output for clang -O0 x86-64 switches whose case labels start above zero. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/9996 is closed by c93917a622211349998f641de54cfdbe0e0e5bee, milestone 12.2.1, which is not yet released. This limitation is recorded for parsed 12.2 releases whose patch is below 12.2.1, including a zero patch and a suffix, and clears on 12.2.1. REA's verified switch lane compiles with -O2 and does not cover this shape.; Known provider defect ghidra-10154 (jump-table-unrecovered-function-truncated): Ghidra 12.2 leaves an aarch64 switch unrecovered when it is a byte-offset bounded by and-0xff. The function body stops at the indirect branch. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/10154 is open and names a Swift -O swift-enum switch; it has no fix commit and no milestone. REA reproduced the unrecovered jump table on the exact 12.2 build with an AArch64 ELF object of that instruction shape. A compare-bounded byte table still recovers. This record stays on every admitted build until a release is known to clear it.; Pseudocode is Ghidra decompiler output, not original source and not text-equivalent to Hopper output.; External functions and functions without an analyzable body return null; other decompiler failures remain explicit.
// pseudocode: provider-specific; not original source


/* WARNING: Removing unreachable block (ram,0x00401223) */
/* WARNING: Removing unreachable block (ram,0x0040122a) */
/* WARNING: Removing unreachable block (ram,0x00401233) */
/* WARNING: Globals starting with '_' overlap smaller symbols at the same address */

int __cdecl FUN_00401030(undefined1 param_1)

{
  undefined4 *puVar1;
  int iVar2;
  undefined4 *puVar3;
  int iVar4;
  FILE *_File;
  undefined4 *puVar5;
  size_t sVar6;
  void *_Dst;
  int unaff_FS_OFFSET;
  bool bVar7;
  undefined4 uVar8;
  undefined4 uVar9;
  undefined4 uVar10;
  int local_30;
  _startupinfo local_24 [3];
  undefined1 *local_18;
  
  local_18 = &param_1;
  iVar4 = *(int *)(*(int *)(unaff_FS_OFFSET + 0x18) + 4);
  while( true ) {
    iVar2 = 0;
    LOCK();
    bVar7 = DAT_0043b01c == 0;
    if (bVar7) {
      DAT_0043b01c = iVar4;
    }
    else {
      iVar2 = DAT_0043b01c;
    }
    UNLOCK();
    if (bVar7) {
      local_30 = 0;
      goto LAB_0040107b;
    }
    if (iVar4 == iVar2) break;
    Sleep(1000);
  }
  local_30 = 1;
LAB_0040107b:
  if (DAT_0043b020 != 1) {
    if (DAT_0043b020 != 0) {
      DAT_0043b004 = 1;
LAB_0040109f:
      if (local_30 == 0) {
        LOCK();
        DAT_0043b01c = local_30;
        UNLOCK();
      }
      uVar10 = 0;
      uVar9 = 2;
      uVar8 = 0;
      tls_callback_0(0,2);
      puVar3 = (undefined4 *)__p___initenv(uVar8,uVar9,uVar10);
      *puVar3 = DAT_0043b00c;
      iVar4 = FUN_00415860();
      if (DAT_0043b008 == 0) {
                    /* WARNING: Subroutine does not return */
        exit(iVar4);
      }
      if (DAT_0043b004 == 0) {
        _cexit();
        return iVar4;
      }
      return iVar4;
    }
    DAT_0043b020 = 1;
    _File = (FILE *)FUN_00410a30(2);
    setvbuf(_File,(char *)0x0,4,0);
    iVar4 = atexit((_func_4879 *)&LAB_00401010);
    if (iVar4 == 0) {
      FUN_004018b0();
      DAT_0043b058 = SetUnhandledExceptionFilter((LPTOP_LEVEL_EXCEPTION_FILTER)&LAB_00401de0);
      FUN_00410a00(&LAB_00401000);
      FUN_00402240();
      _DAT_0043b034 = 1;
      _DAT_0043b030 = 1;
      _DAT_0043b02c = 1;
      DAT_0043b008 = 0;
      if (DAT_0043b040 != 0) goto LAB_00401380;
      __set_app_type(1);
      do {
        puVar3 = (undefined4 *)__p__fmode();
        *puVar3 = DAT_0043b054;
        puVar3 = (undefined4 *)__p__commode();
        *puVar3 = DAT_0043b03c;
        iVar4 = FUN_00401570();
        if (-1 < iVar4) {
          if (DAT_0041700c == 1) {
            FUN_00401c20(FUN_00401670);
          }
          if (DAT_00417004 == -1) {
            FUN_00410a10(-1);
          }
          iVar4 = FUN_00410850(&DAT_0043ab9c,(undefined4 *)&DAT_0043aba0);
          if (iVar4 != 0) goto LAB_00401425;
          local_24[0].newmode = DAT_0043b028;
          iVar2 = FUN_00410880(&DAT_0043b014,(int *)&DAT_0043b010,&DAT_0043b00c,DAT_0043b024,
                               local_24);
          iVar4 = DAT_0043b014;
          if ((-1 < iVar2) &&
             (puVar5 = malloc(DAT_0043b014 * 4 + 4), puVar3 = DAT_0043b010,
             puVar5 != (undefined4 *)0x0)) {
            if (iVar4 < 1) {
              puVar3 = puVar5;
LAB_004013a1:
              *puVar3 = 0;
              DAT_0043b010 = puVar5;
              initterm(&DAT_0043ab94,&DAT_0043ab98);
              FUN_00401550();
              DAT_0043b020 = 2;
              goto LAB_0040109f;
            }
            iVar2 = 0;
            while( true ) {
              sVar6 = strlen((char *)puVar3[iVar2]);
              _Dst = malloc(sVar6 + 1);
              puVar5[iVar2] = _Dst;
              if (_Dst == (void *)0x0) break;
              puVar1 = puVar3 + iVar2;
              iVar2 = iVar2 + 1;
              memcpy(_Dst,(void *)*puVar1,sVar6 + 1);
              if (iVar4 == iVar2) {
                puVar3 = puVar5 + iVar4;
                goto LAB_004013a1;
              }
            }
          }
        }
        _amsg_exit(8);
LAB_00401380:
        __set_app_type(2);
      } while( true );
    }
    goto LAB_0040143d;
  }
LAB_00401431:
  _amsg_exit(0x1f);
LAB_0040143d:
                    /* WARNING: Subroutine does not return */
  abort();
LAB_00401425:
  _amsg_exit(10);
  goto LAB_00401431;
}

