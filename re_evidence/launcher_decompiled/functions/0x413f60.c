// rea decompile_all
// name: FUN_00413f60
// address: 0x413f60
// body: available
// range: 0x413f60-0x4140f3 inclusive
// range: 0x4140f8-0x4140fb inclusive
// range: 0x414100-0x414103 inclusive
// range: 0x414108-0x41410e inclusive
// range: 0x414110-0x414135 inclusive
// non_contiguous: true
// provider: Ghidra 12.2 (ghidra)
// analysis_profile: aeca87655413b72cac9c25d3bdcb7fa0c9a10a560db8df8f95afd8affa2e2776
// limitations: Ghidra Program checkpoint mode is enabled (REA_GHIDRA_CHECKPOINT_DIR). Opening the same target/profile automatically restores saved analysis, names, comments and types; no separate save or restore tool is needed. Restored analysis is retained state, not a fresh discovery.; REA saves initial completed analysis and metadata changes on normal close (close_binary in MCP). A failed save retains the live session for close retry. Cancellation or process failure can lose changes after the last successful save; unfinished initial auto-analysis is not resumable.; The live project is a temporary working copy. Checkpoints persist in REA_GHIDRA_CHECKPOINT_DIR; source executables and caller-selected source projects are not modified.; Default-space addresses use lowercase 0x-prefixed hexadecimal; other address spaces use <percent-encoded-space>:0x<hex>.; Restored owned Program /Users/t/.gemini/antigravity/scratch/kartrider-rs/re_evidence/ghidra_cache/c5e5d4f4f298623950e8ad2f5a31cb0c2a2eae1631f1ed8c47025f53941e4242/program-d8b682ea-d515-4964-b0e2-19e54aee4e2c.gzf (SHA-256 3b70dcbebd0b2eab75b823ec14ed257289c19e5a665f7cab22dc1117af74c8bb); auto-analysis was not rerun.; macOS sessions require a matching executable Ghidra native decompiler; REA checks for it but does not build native components or change Gatekeeper quarantine state.; Known provider defect ghidra-9996 (jump-table-flow-references-omitted): Ghidra 12.2 can omit jump-table flow references and emit incorrect decompiler output for clang -O0 x86-64 switches whose case labels start above zero. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/9996 is closed by c93917a622211349998f641de54cfdbe0e0e5bee, milestone 12.2.1, which is not yet released. This limitation is recorded for parsed 12.2 releases whose patch is below 12.2.1, including a zero patch and a suffix, and clears on 12.2.1. REA's verified switch lane compiles with -O2 and does not cover this shape.; Known provider defect ghidra-10154 (jump-table-unrecovered-function-truncated): Ghidra 12.2 leaves an aarch64 switch unrecovered when it is a byte-offset bounded by and-0xff. The function body stops at the indirect branch. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/10154 is open and names a Swift -O swift-enum switch; it has no fix commit and no milestone. REA reproduced the unrecovered jump table on the exact 12.2 build with an AArch64 ELF object of that instruction shape. A compare-bounded byte table still recovers. This record stays on every admitted build until a release is known to clear it.; Pseudocode is Ghidra decompiler output, not original source and not text-equivalent to Hopper output.; External functions and functions without an analyzable body return null; other decompiler failures remain explicit.
// pseudocode: provider-specific; not original source


void __cdecl FUN_00413f60(int *param_1,short *param_2)

{
  short *psVar1;
  short sVar2;
  int iVar3;
  uint _NewSize;
  void *pvVar4;
  int iVar5;
  uint uVar6;
  uint uVar7;
  
  if (*param_2 == 0) {
    uVar7 = 0;
  }
  else {
    uVar7 = 0;
    do {
      uVar7 = uVar7 + 1;
    } while (param_2[uVar7] != 0);
  }
  iVar5 = param_1[1];
  _NewSize = param_1[2];
  uVar6 = iVar5 + 4;
  if (_NewSize < uVar6) {
    do {
      if (_NewSize == 0) {
        if (uVar6 < 0x41) {
          _NewSize = 0x40;
          break;
        }
        _NewSize = 0x80;
        if (uVar6 < 0x81) break;
      }
      _NewSize = _NewSize * 2;
    } while (_NewSize < uVar6);
    param_1[2] = _NewSize;
    pvVar4 = realloc((void *)*param_1,_NewSize);
    iVar5 = param_1[1];
    *param_1 = (int)pvVar4;
  }
  else {
    pvVar4 = (void *)*param_1;
  }
  param_1[1] = iVar5 + 1;
  *(char *)((int)pvVar4 + iVar5) = (char)uVar7;
  iVar5 = 3;
  uVar6 = uVar7;
  do {
    iVar3 = param_1[1];
    param_1[1] = iVar3 + 1;
    *(char *)(*param_1 + iVar3) = (char)(uVar6 >> 8);
    iVar5 = iVar5 + -1;
    uVar6 = uVar6 >> 8;
  } while (iVar5 != 0);
  if (uVar7 != 0) {
    psVar1 = param_2 + uVar7;
    do {
      iVar5 = param_1[1];
      uVar6 = param_1[2];
      sVar2 = *param_2;
      uVar7 = iVar5 + 1;
      if (uVar6 < uVar7) {
        do {
          if (uVar6 == 0) {
            if (uVar7 < 0x41) {
              uVar6 = 0x40;
              break;
            }
            uVar6 = 0x80;
            if (uVar7 < 0x81) break;
          }
          uVar6 = uVar6 * 2;
        } while (uVar6 < uVar7);
        param_1[2] = uVar6;
        pvVar4 = realloc((void *)*param_1,uVar6);
        iVar5 = param_1[1];
        *param_1 = (int)pvVar4;
        uVar7 = iVar5 + 1;
      }
      else {
        pvVar4 = (void *)*param_1;
      }
      param_1[1] = uVar7;
      *(char *)((int)pvVar4 + iVar5) = (char)sVar2;
      iVar5 = param_1[1];
      uVar6 = param_1[2];
      sVar2 = *param_2;
      uVar7 = iVar5 + 1;
      if (uVar6 < uVar7) {
        do {
          if (uVar6 == 0) {
            if (uVar7 < 0x41) {
              uVar6 = 0x40;
              break;
            }
            uVar6 = 0x80;
            if (uVar7 < 0x81) break;
          }
          uVar6 = uVar6 * 2;
        } while (uVar6 < uVar7);
        param_1[2] = uVar6;
        pvVar4 = realloc((void *)*param_1,uVar6);
        iVar5 = param_1[1];
        *param_1 = (int)pvVar4;
        uVar7 = iVar5 + 1;
      }
      else {
        pvVar4 = (void *)*param_1;
      }
      param_1[1] = uVar7;
      param_2 = param_2 + 1;
      *(char *)((int)pvVar4 + iVar5) = (char)((ushort)sVar2 >> 8);
    } while (param_2 != psVar1);
  }
  return;
}

