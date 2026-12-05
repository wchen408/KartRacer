// rea decompile_all
// name: FUN_0040c3e0
// address: 0x40c3e0
// body: available
// range: 0x40c3e0-0x40c46a inclusive
// range: 0x40c470-0x40c4ac inclusive
// range: 0x40c4b0-0x40c4e9 inclusive
// range: 0x40c4f0-0x40c529 inclusive
// range: 0x40c530-0x40c546 inclusive
// range: 0x40c550-0x40c574 inclusive
// range: 0x40c578-0x40c58d inclusive
// non_contiguous: true
// provider: Ghidra 12.2 (ghidra)
// analysis_profile: aeca87655413b72cac9c25d3bdcb7fa0c9a10a560db8df8f95afd8affa2e2776
// limitations: Ghidra Program checkpoint mode is enabled (REA_GHIDRA_CHECKPOINT_DIR). Opening the same target/profile automatically restores saved analysis, names, comments and types; no separate save or restore tool is needed. Restored analysis is retained state, not a fresh discovery.; REA saves initial completed analysis and metadata changes on normal close (close_binary in MCP). A failed save retains the live session for close retry. Cancellation or process failure can lose changes after the last successful save; unfinished initial auto-analysis is not resumable.; The live project is a temporary working copy. Checkpoints persist in REA_GHIDRA_CHECKPOINT_DIR; source executables and caller-selected source projects are not modified.; Default-space addresses use lowercase 0x-prefixed hexadecimal; other address spaces use <percent-encoded-space>:0x<hex>.; Restored owned Program /Users/t/.gemini/antigravity/scratch/kartrider-rs/re_evidence/ghidra_cache/c5e5d4f4f298623950e8ad2f5a31cb0c2a2eae1631f1ed8c47025f53941e4242/program-d8b682ea-d515-4964-b0e2-19e54aee4e2c.gzf (SHA-256 3b70dcbebd0b2eab75b823ec14ed257289c19e5a665f7cab22dc1117af74c8bb); auto-analysis was not rerun.; macOS sessions require a matching executable Ghidra native decompiler; REA checks for it but does not build native components or change Gatekeeper quarantine state.; Known provider defect ghidra-9996 (jump-table-flow-references-omitted): Ghidra 12.2 can omit jump-table flow references and emit incorrect decompiler output for clang -O0 x86-64 switches whose case labels start above zero. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/9996 is closed by c93917a622211349998f641de54cfdbe0e0e5bee, milestone 12.2.1, which is not yet released. This limitation is recorded for parsed 12.2 releases whose patch is below 12.2.1, including a zero patch and a suffix, and clears on 12.2.1. REA's verified switch lane compiles with -O2 and does not cover this shape.; Known provider defect ghidra-10154 (jump-table-unrecovered-function-truncated): Ghidra 12.2 leaves an aarch64 switch unrecovered when it is a byte-offset bounded by and-0xff. The function body stops at the indirect branch. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/10154 is open and names a Swift -O swift-enum switch; it has no fix commit and no milestone. REA reproduced the unrecovered jump table on the exact 12.2 build with an AArch64 ELF object of that instruction shape. A compare-bounded byte table still recovers. This record stays on every admitted build until a release is known to clear it.; Pseudocode is Ghidra decompiler output, not original source and not text-equivalent to Hopper output.; External functions and functions without an analyzable body return null; other decompiler failures remain explicit.
// pseudocode: provider-specific; not original source


int __cdecl FUN_0040c3e0(ulonglong param_1,int *param_2,int *param_3)

{
  int iVar1;
  uint uVar2;
  int iVar3;
  uint uVar4;
  byte bVar5;
  uint uVar6;
  int iVar7;
  uint local_18;
  uint uStack_14;
  
  iVar1 = FUN_0040b7a0(1);
  if (iVar1 != 0) {
    uStack_14 = (uint)(param_1 >> 0x20);
    local_18 = (uint)param_1;
    uVar2 = uStack_14 & 0xfffff;
    uVar6 = uStack_14 >> 0x14 & 0x7ff;
    if (uVar6 == 0) {
      if (local_18 == 0) {
        *(undefined4 *)(iVar1 + 0x10) = 1;
        iVar7 = 0;
        for (uVar6 = uVar2; (uVar6 & 1) == 0; uVar6 = uVar6 >> 1 | 0x80000000) {
          iVar7 = iVar7 + 1;
        }
        uVar2 = uVar2 >> ((byte)iVar7 & 0x1f);
        iVar7 = iVar7 + -0x412;
        iVar3 = 0x20;
        *(uint *)(iVar1 + 0x14) = uVar2;
      }
      else {
        iVar7 = 0;
        for (uVar6 = local_18; (uVar6 & 1) == 0; uVar6 = uVar6 >> 1 | 0x80000000) {
          iVar7 = iVar7 + 1;
        }
        if (iVar7 == 0) {
          *(uint *)(iVar1 + 0x14) = local_18;
          *(uint *)(iVar1 + 0x18) = uVar2;
          if ((param_1 & 0xfffff00000000) != 0) {
            *(undefined4 *)(iVar1 + 0x10) = 2;
            iVar3 = 0x40;
            iVar7 = -0x432;
            goto LAB_0040c491;
          }
          iVar3 = 1;
        }
        else {
          bVar5 = (byte)iVar7;
          uVar6 = uVar2 >> (bVar5 & 0x1f);
          *(uint *)(iVar1 + 0x18) = uVar6;
          *(uint *)(iVar1 + 0x14) = uVar2 << (-bVar5 & 0x1f) | local_18 >> (bVar5 & 0x1f);
          iVar3 = 2 - (uint)(uVar6 == 0);
        }
        *(int *)(iVar1 + 0x10) = iVar3;
        iVar7 = iVar7 + -0x432;
        uVar2 = *(uint *)(iVar1 + 0x10 + iVar3 * 4);
        iVar3 = iVar3 << 5;
      }
LAB_0040c491:
      uVar6 = 0x1f;
      if (uVar2 != 0) {
        for (; uVar2 >> uVar6 == 0; uVar6 = uVar6 - 1) {
        }
      }
      *param_2 = iVar7;
      *param_3 = iVar3 - (uVar6 ^ 0x1f);
      return iVar1;
    }
    uVar2 = uVar2 | 0x100000;
    if (local_18 == 0) {
      *(undefined4 *)(iVar1 + 0x10) = 1;
      iVar3 = 0;
      for (uVar4 = uVar2; (uVar4 & 1) == 0; uVar4 = uVar4 >> 1 | 0x80000000) {
        iVar3 = iVar3 + 1;
      }
      iVar7 = iVar3 + 0x20;
      *(uint *)(iVar1 + 0x14) = uVar2 >> ((byte)iVar3 & 0x1f);
      iVar3 = 0x35 - iVar7;
    }
    else {
      iVar7 = 0;
      for (uVar4 = local_18; (uVar4 & 1) == 0; uVar4 = uVar4 >> 1 | 0x80000000) {
        iVar7 = iVar7 + 1;
      }
      if (iVar7 == 0) {
        *(uint *)(iVar1 + 0x18) = uVar2;
        iVar3 = 0x35;
        *(uint *)(iVar1 + 0x14) = local_18;
        *(undefined4 *)(iVar1 + 0x10) = 2;
      }
      else {
        bVar5 = (byte)iVar7;
        uVar4 = uVar2 >> (bVar5 & 0x1f);
        *(uint *)(iVar1 + 0x18) = uVar4;
        *(uint *)(iVar1 + 0x14) = local_18 >> (bVar5 & 0x1f) | uVar2 << (-bVar5 & 0x1f);
        iVar3 = 0x35 - iVar7;
        *(uint *)(iVar1 + 0x10) = 2 - (uint)(uVar4 == 0);
      }
    }
    *param_2 = (uVar6 - 0x433) + iVar7;
    *param_3 = iVar3;
  }
  return iVar1;
}

