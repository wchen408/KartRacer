// rea decompile_all
// name: FUN_004144d0
// address: 0x4144d0
// body: available
// range: 0x4144d0-0x414596 inclusive
// range: 0x4145a0-0x414667 inclusive
// range: 0x414670-0x41468c inclusive
// range: 0x414690-0x4146fd inclusive
// range: 0x414700-0x41474a inclusive
// range: 0x414750-0x414830 inclusive
// non_contiguous: true
// provider: Ghidra 12.2 (ghidra)
// analysis_profile: aeca87655413b72cac9c25d3bdcb7fa0c9a10a560db8df8f95afd8affa2e2776
// limitations: Ghidra Program checkpoint mode is enabled (REA_GHIDRA_CHECKPOINT_DIR). Opening the same target/profile automatically restores saved analysis, names, comments and types; no separate save or restore tool is needed. Restored analysis is retained state, not a fresh discovery.; REA saves initial completed analysis and metadata changes on normal close (close_binary in MCP). A failed save retains the live session for close retry. Cancellation or process failure can lose changes after the last successful save; unfinished initial auto-analysis is not resumable.; The live project is a temporary working copy. Checkpoints persist in REA_GHIDRA_CHECKPOINT_DIR; source executables and caller-selected source projects are not modified.; Default-space addresses use lowercase 0x-prefixed hexadecimal; other address spaces use <percent-encoded-space>:0x<hex>.; Restored owned Program /Users/t/.gemini/antigravity/scratch/kartrider-rs/re_evidence/ghidra_cache/c5e5d4f4f298623950e8ad2f5a31cb0c2a2eae1631f1ed8c47025f53941e4242/program-d8b682ea-d515-4964-b0e2-19e54aee4e2c.gzf (SHA-256 3b70dcbebd0b2eab75b823ec14ed257289c19e5a665f7cab22dc1117af74c8bb); auto-analysis was not rerun.; macOS sessions require a matching executable Ghidra native decompiler; REA checks for it but does not build native components or change Gatekeeper quarantine state.; Known provider defect ghidra-9996 (jump-table-flow-references-omitted): Ghidra 12.2 can omit jump-table flow references and emit incorrect decompiler output for clang -O0 x86-64 switches whose case labels start above zero. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/9996 is closed by c93917a622211349998f641de54cfdbe0e0e5bee, milestone 12.2.1, which is not yet released. This limitation is recorded for parsed 12.2 releases whose patch is below 12.2.1, including a zero patch and a suffix, and clears on 12.2.1. REA's verified switch lane compiles with -O2 and does not cover this shape.; Known provider defect ghidra-10154 (jump-table-unrecovered-function-truncated): Ghidra 12.2 leaves an aarch64 switch unrecovered when it is a byte-offset bounded by and-0xff. The function body stops at the indirect branch. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/10154 is open and names a Swift -O swift-enum switch; it has no fix commit and no milestone. REA reproduced the unrecovered jump table on the exact 12.2 build with an AArch64 ELF object of that instruction shape. A compare-bounded byte table still recovers. This record stays on every admitted build until a release is known to clear it.; Pseudocode is Ghidra decompiler output, not original source and not text-equivalent to Hopper output.; External functions and functions without an analyzable body return null; other decompiler failures remain explicit.
// pseudocode: provider-specific; not original source


/* WARNING: Unable to track spacebase fully for stack */

void __cdecl FUN_004144d0(undefined4 param_1,undefined1 param_2)

{
  int *piVar1;
  uint uVar2;
  uint uVar3;
  void *pvVar4;
  uint uVar5;
  uint uVar6;
  undefined4 uVar7;
  int iVar8;
  undefined4 unaff_EBX;
  uint *puVar9;
  uint *puVar10;
  uint *puVar11;
  SOCKET *pSVar12;
  undefined1 *puVar13;
  SOCKET *pSVar14;
  undefined1 *puVar15;
  SOCKET *pSVar16;
  undefined4 uStackY_14;
  
  uStackY_14 = 0x4144de;
  uVar3 = FUN_004026a0(unaff_EBX);
  iVar8 = -uVar3;
  *(undefined4 *)((int)register0x00000010 + iVar8 + -0x10) = 0x20000;
  *(undefined4 *)((int)&uStackY_14 + iVar8) = 0x4144ec;
  pvVar4 = malloc(*(size_t *)((int)register0x00000010 + iVar8 + -0x10));
  *(void **)(&param_2 + iVar8) = pvVar4;
  if (pvVar4 != (void *)0x0) {
    DAT_004176a0 = 0;
    DAT_004177e0 = 0;
    DAT_004171cc = 0;
    *(undefined4 *)((int)&uStackY_14 + iVar8) = 0x41451b;
    FUN_004119f0();
    pSVar16 = (SOCKET *)((int)register0x00000010 + iVar8 + -0x10);
    if (DAT_004171cc == 0) {
      uVar3 = 0;
      pSVar16 = (SOCKET *)((int)register0x00000010 + iVar8 + -0x10);
      do {
        pSVar16[3] = 0;
        pSVar16[1] = (SOCKET)(pSVar16 + 0xc);
        pSVar16[2] = 0x10000;
        *pSVar16 = DAT_004171c8;
        puVar9 = pSVar16 + -1;
        pSVar16[-1] = 0x414556;
        uVar5 = recv(*pSVar16,(char *)pSVar16[1],pSVar16[2],pSVar16[3]);
        pSVar16 = puVar9 + -4;
        if ((int)uVar5 < 1) break;
        *puVar9 = uVar5 + uVar3;
        if (0x20000 < uVar5 + uVar3) {
          puVar9[-4] = 2;
          pSVar16 = puVar9 + -5;
          puVar9[-5] = 0x41480c;
          uVar7 = (*(code *)PTR_FUN_004171c0)();
          pSVar16[2] = 0x30;
          pSVar16[3] = uVar7;
          pSVar16[1] = 1;
          *pSVar16 = (SOCKET)"[net] receive buffer overflow, dropping session\n";
          pSVar16[-1] = 0x41482c;
          fwrite((void *)*pSVar16,pSVar16[1],pSVar16[2],(FILE *)pSVar16[3]);
          break;
        }
        uVar2 = puVar9[2];
        puVar9[-2] = uVar5;
        puVar9[-3] = (uint)(puVar9 + 8);
        puVar9[-4] = uVar3 + uVar2;
        puVar9[-5] = 0x41458e;
        memcpy((void *)puVar9[-4],(void *)puVar9[-3],puVar9[-2]);
        pSVar16 = puVar9 + -4;
        puVar9[3] = uVar2 + 4;
        do {
          uVar3 = DAT_004176a0;
          if (pSVar16[4] < 4) {
LAB_00414700:
            uVar3 = pSVar16[4];
            goto LAB_00414704;
          }
          uVar5 = *(uint *)pSVar16[6];
          if (DAT_004176a0 != 0) {
            uVar5 = *(uint *)pSVar16[6] ^ DAT_004176a0 ^ 0xf834a608;
          }
          uVar2 = uVar5 - 4;
          if (0xfffc < uVar2) {
            *pSVar16 = 2;
            puVar11 = pSVar16 + -1;
            pSVar16 = pSVar16 + -1;
            *puVar11 = 0x41475d;
            uVar7 = (*(code *)PTR_FUN_004171c0)();
            pSVar16[2] = uVar5;
            pSVar16[1] = (SOCKET)"[net] bogus frame length %u, dropping session\n";
            *pSVar16 = uVar7;
            pSVar16[-1] = 0x414771;
            FUN_004026d0((FILE *)*pSVar16,(byte *)pSVar16[1],*(float10 *)(pSVar16 + 2));
            iVar8 = 0;
            LOCK();
            if (DAT_004171cc == 0) {
              DAT_004171cc = 1;
            }
            else {
              iVar8 = DAT_004171cc;
            }
            UNLOCK();
            if (iVar8 == 0) {
              pSVar16[1] = 2;
              *pSVar16 = DAT_004171c8;
              pSVar12 = pSVar16 + -1;
              pSVar16[-1] = 0x4147a3;
              shutdown(*pSVar16,pSVar16[1]);
              *(undefined4 *)((int)pSVar12 + -8) = DAT_004171c8;
              puVar13 = (undefined1 *)((int)pSVar12 + -0xc);
              *(undefined4 *)((int)pSVar12 + -0xc) = 0x4147b4;
              closesocket(*(SOCKET *)((int)pSVar12 + -8));
              pSVar16 = (SOCKET *)(puVar13 + -4);
              DAT_004171c8 = 0xffffffff;
              uVar3 = 0;
              goto LAB_00414704;
            }
            break;
          }
          pSVar16[5] = uVar5 + 4;
          if (pSVar16[4] < uVar5 + 4) goto LAB_00414700;
          uVar6 = 1;
          if (uVar2 != 0) {
            uVar6 = uVar2;
          }
          *pSVar16 = uVar6;
          pSVar16[-1] = 0x41460d;
          pvVar4 = malloc(*pSVar16);
          if (pvVar4 == (void *)0x0) break;
          pSVar16[2] = uVar2;
          *pSVar16 = (SOCKET)pvVar4;
          pSVar16[1] = pSVar16[7];
          pSVar16[-1] = 0x41462b;
          memcpy((void *)*pSVar16,(void *)pSVar16[1],pSVar16[2]);
          if (uVar3 != 0) {
            uVar5 = *(uint *)(pSVar16[6] + uVar5);
            pSVar16[2] = uVar3;
            pSVar16[1] = uVar2;
            *pSVar16 = (SOCKET)pvVar4;
            pSVar16[-1] = 0x4146b1;
            uVar6 = FUN_00413100((uint *)*pSVar16,pSVar16[1],pSVar16[2]);
            if ((uVar5 ^ uVar3 ^ 0xc9f84a90) != uVar6) {
              *pSVar16 = 2;
              puVar10 = pSVar16 + -1;
              pSVar16 = pSVar16 + -1;
              *puVar10 = 0x4146c2;
              uVar7 = (*(code *)PTR_FUN_004171c0)();
              pSVar16[2] = 0x24;
              pSVar16[3] = uVar7;
              pSVar16[1] = 1;
              *pSVar16 = (SOCKET)"Different checksum while decrypting\n";
              pSVar16[-1] = 0x4146e2;
              fwrite((void *)*pSVar16,pSVar16[1],pSVar16[2],(FILE *)pSVar16[3]);
            }
            DAT_004176a0 = DAT_004176a0 + 0x1473f19;
            if (DAT_004176a0 == 0) {
              DAT_004176a0 = 1;
            }
          }
          piVar1 = (int *)(pSVar16 + 4);
          *piVar1 = *piVar1 - pSVar16[5];
          if (*piVar1 != 0) {
            pSVar16[2] = pSVar16[4];
            *pSVar16 = pSVar16[6];
            pSVar16[1] = pSVar16[6] + pSVar16[5];
            pSVar16[-1] = 0x41468b;
            memmove((void *)*pSVar16,(void *)pSVar16[1],pSVar16[2]);
          }
          if (DAT_004171cc == 0) {
            pSVar16[2] = uVar2;
            pSVar16[1] = (SOCKET)pvVar4;
            *pSVar16 = (SOCKET)(pSVar16 + 8);
            pSVar16[-1] = 0x41465b;
            FUN_00412c20((undefined4 *)*pSVar16,pSVar16[1],pSVar16[2]);
            *pSVar16 = (SOCKET)(pSVar16 + 8);
            pSVar16[-1] = 0x414663;
            FUN_00411ae0((int *)*pSVar16);
          }
          *pSVar16 = (SOCKET)pvVar4;
          pSVar16[-1] = 0x4145a8;
          free((void *)*pSVar16);
        } while (DAT_004171cc == 0);
        uVar3 = 0;
LAB_00414704:
      } while (DAT_004171cc == 0);
    }
    *pSVar16 = pSVar16[6];
    pSVar16[-1] = 0x41471d;
    free((void *)*pSVar16);
    iVar8 = 0;
    LOCK();
    if (DAT_004171cc == 0) {
      DAT_004171cc = 1;
    }
    else {
      iVar8 = DAT_004171cc;
    }
    UNLOCK();
    if (iVar8 == 0) {
      pSVar16[1] = 2;
      *pSVar16 = DAT_004171c8;
      pSVar14 = pSVar16 + -1;
      pSVar16[-1] = 0x4147dc;
      shutdown(*pSVar16,pSVar16[1]);
      *(undefined4 *)((int)pSVar14 + -8) = DAT_004171c8;
      puVar15 = (undefined1 *)((int)pSVar14 + -0xc);
      *(undefined4 *)((int)pSVar14 + -0xc) = 0x4147ed;
      closesocket(*(SOCKET *)((int)pSVar14 + -8));
      pSVar16 = (SOCKET *)(puVar15 + -4);
      DAT_004171c8 = 0xffffffff;
    }
    *pSVar16 = (SOCKET)"Client disconnected.";
    pSVar16[-1] = 0x414740;
    puts((char *)*pSVar16);
  }
  return;
}

