// rea decompile_all
// name: FUN_00405740
// address: 0x405740
// body: available
// range: 0x405740-0x4058f0 inclusive
// range: 0x4058f8-0x4059a5 inclusive
// range: 0x4059b0-0x405a16 inclusive
// range: 0x405a20-0x405a2e inclusive
// range: 0x405a30-0x405a53 inclusive
// range: 0x405a58-0x405a85 inclusive
// range: 0x405a90-0x405abd inclusive
// range: 0x405ac0-0x405b06 inclusive
// range: 0x405b10-0x405b59 inclusive
// range: 0x405b60-0x405b74 inclusive
// range: 0x405b78-0x405b8c inclusive
// range: 0x405b90-0x405c5e inclusive
// range: 0x405c60-0x405c80 inclusive
// range: 0x405c88-0x405ce5 inclusive
// range: 0x405cf0-0x405cf6 inclusive
// range: 0x405d00-0x405d12 inclusive
// range: 0x405d18-0x405e5d inclusive
// range: 0x405e60-0x405e80 inclusive
// range: 0x405e88-0x405e97 inclusive
// range: 0x405ea0-0x405ed3 inclusive
// range: 0x405ed8-0x406070 inclusive
// range: 0x406078-0x40609c inclusive
// range: 0x4060a0-0x4062fa inclusive
// range: 0x406300-0x406410 inclusive
// range: 0x406418-0x406704 inclusive
// range: 0x406708-0x406ccb inclusive
// range: 0x406cd0-0x406e99 inclusive
// range: 0x406ea0-0x406edd inclusive
// range: 0x406ee0-0x406f72 inclusive
// range: 0x406f78-0x406ff3 inclusive
// range: 0x406ff8-0x4071ce inclusive
// range: 0x4071d0-0x4071e8 inclusive
// range: 0x4071f0-0x407248 inclusive
// range: 0x407250-0x407427 inclusive
// range: 0x407430-0x407616 inclusive
// range: 0x407620-0x407684 inclusive
// range: 0x407688-0x4077c8 inclusive
// range: 0x4077d0-0x407906 inclusive
// range: 0x407910-0x40794e inclusive
// range: 0x407950-0x40799e inclusive
// range: 0x4079a0-0x407a2a inclusive
// range: 0x407a30-0x407aa5 inclusive
// range: 0x407ac0-0x407af7 inclusive
// range: 0x407b00-0x407b98 inclusive
// range: 0x407ba0-0x407e1c inclusive
// range: 0x407e20-0x407ea8 inclusive
// range: 0x407eb0-0x407f75 inclusive
// range: 0x407f80-0x40828b inclusive
// range: 0x408290-0x408618 inclusive
// range: 0x408620-0x408784 inclusive
// range: 0x408788-0x408a14 inclusive
// range: 0x408a18-0x4096b5 inclusive
// non_contiguous: true
// provider: Ghidra 12.2 (ghidra)
// analysis_profile: aeca87655413b72cac9c25d3bdcb7fa0c9a10a560db8df8f95afd8affa2e2776
// limitations: Ghidra Program checkpoint mode is enabled (REA_GHIDRA_CHECKPOINT_DIR). Opening the same target/profile automatically restores saved analysis, names, comments and types; no separate save or restore tool is needed. Restored analysis is retained state, not a fresh discovery.; REA saves initial completed analysis and metadata changes on normal close (close_binary in MCP). A failed save retains the live session for close retry. Cancellation or process failure can lose changes after the last successful save; unfinished initial auto-analysis is not resumable.; The live project is a temporary working copy. Checkpoints persist in REA_GHIDRA_CHECKPOINT_DIR; source executables and caller-selected source projects are not modified.; Default-space addresses use lowercase 0x-prefixed hexadecimal; other address spaces use <percent-encoded-space>:0x<hex>.; Restored owned Program /Users/t/.gemini/antigravity/scratch/kartrider-rs/re_evidence/ghidra_cache/c5e5d4f4f298623950e8ad2f5a31cb0c2a2eae1631f1ed8c47025f53941e4242/program-d8b682ea-d515-4964-b0e2-19e54aee4e2c.gzf (SHA-256 3b70dcbebd0b2eab75b823ec14ed257289c19e5a665f7cab22dc1117af74c8bb); auto-analysis was not rerun.; macOS sessions require a matching executable Ghidra native decompiler; REA checks for it but does not build native components or change Gatekeeper quarantine state.; Known provider defect ghidra-9996 (jump-table-flow-references-omitted): Ghidra 12.2 can omit jump-table flow references and emit incorrect decompiler output for clang -O0 x86-64 switches whose case labels start above zero. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/9996 is closed by c93917a622211349998f641de54cfdbe0e0e5bee, milestone 12.2.1, which is not yet released. This limitation is recorded for parsed 12.2 releases whose patch is below 12.2.1, including a zero patch and a suffix, and clears on 12.2.1. REA's verified switch lane compiles with -O2 and does not cover this shape.; Known provider defect ghidra-10154 (jump-table-unrecovered-function-truncated): Ghidra 12.2 leaves an aarch64 switch unrecovered when it is a byte-offset bounded by and-0xff. The function body stops at the indirect branch. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/10154 is open and names a Swift -O swift-enum switch; it has no fix commit and no milestone. REA reproduced the unrecovered jump table on the exact 12.2 build with an AArch64 ELF object of that instruction shape. A compare-bounded byte table still recovers. This record stays on every admitted build until a release is known to clear it.; Pseudocode is Ghidra decompiler output, not original source and not text-equivalent to Hopper output.; External functions and functions without an analyzable body return null; other decompiler failures remain explicit.
// pseudocode: provider-specific; not original source


int __cdecl FUN_00405740(WCHAR *param_1,byte *param_2,WCHAR *param_3)

{
  byte bVar1;
  byte bVar2;
  byte *pbVar3;
  uint *puVar4;
  int iVar5;
  code *pcVar6;
  double dVar7;
  bool bVar8;
  WCHAR *pWVar9;
  byte bVar10;
  lconv *plVar11;
  int iVar12;
  uint uVar13;
  size_t sVar14;
  int *piVar15;
  WCHAR *pWVar16;
  int iVar17;
  WCHAR *pWVar18;
  ulong uVar19;
  void *pvVar20;
  WCHAR *pWVar21;
  WCHAR *extraout_ECX;
  WCHAR *extraout_ECX_00;
  WCHAR *extraout_ECX_01;
  WCHAR *extraout_ECX_02;
  WCHAR *extraout_ECX_03;
  WCHAR *extraout_ECX_04;
  WCHAR *extraout_ECX_05;
  WCHAR *extraout_ECX_06;
  WCHAR *extraout_ECX_07;
  WCHAR *extraout_ECX_08;
  WCHAR *extraout_ECX_09;
  WCHAR *extraout_ECX_10;
  WCHAR *extraout_ECX_11;
  WCHAR *extraout_ECX_12;
  WCHAR *extraout_ECX_13;
  undefined4 extraout_ECX_14;
  WCHAR *extraout_ECX_15;
  WCHAR *extraout_ECX_16;
  WCHAR *extraout_ECX_17;
  WCHAR *extraout_ECX_18;
  WCHAR *extraout_ECX_19;
  WCHAR *extraout_ECX_20;
  WCHAR *extraout_ECX_21;
  WCHAR *extraout_ECX_22;
  WCHAR *extraout_ECX_23;
  WCHAR *extraout_ECX_24;
  WCHAR *extraout_ECX_25;
  undefined4 extraout_ECX_26;
  WCHAR *extraout_ECX_27;
  WCHAR *extraout_ECX_28;
  WCHAR *extraout_ECX_29;
  WCHAR *extraout_ECX_30;
  WCHAR *extraout_ECX_31;
  undefined4 extraout_ECX_32;
  WCHAR *extraout_ECX_33;
  WCHAR *extraout_ECX_34;
  WCHAR *extraout_ECX_35;
  WCHAR *extraout_ECX_36;
  WCHAR *extraout_ECX_37;
  WCHAR *extraout_ECX_38;
  WCHAR *extraout_ECX_39;
  WCHAR *extraout_ECX_40;
  undefined4 extraout_ECX_41;
  WCHAR *extraout_ECX_42;
  WCHAR *extraout_ECX_43;
  WCHAR *extraout_ECX_44;
  WCHAR *extraout_ECX_45;
  WCHAR *extraout_ECX_46;
  WCHAR *extraout_ECX_47;
  WCHAR *extraout_ECX_48;
  WCHAR *extraout_ECX_49;
  WCHAR *extraout_ECX_50;
  WCHAR *extraout_ECX_51;
  WCHAR *extraout_ECX_52;
  WCHAR *extraout_ECX_53;
  WCHAR *extraout_ECX_54;
  WCHAR *extraout_ECX_55;
  WCHAR *extraout_ECX_56;
  WCHAR *extraout_ECX_57;
  WCHAR *extraout_ECX_58;
  WCHAR *extraout_ECX_59;
  WCHAR *extraout_ECX_60;
  WCHAR *extraout_ECX_61;
  WCHAR *extraout_ECX_62;
  WCHAR *extraout_ECX_63;
  WCHAR *extraout_ECX_64;
  WCHAR *extraout_ECX_65;
  WCHAR *extraout_ECX_66;
  WCHAR *extraout_ECX_67;
  WCHAR *extraout_ECX_68;
  WCHAR *extraout_ECX_69;
  WCHAR *extraout_ECX_70;
  WCHAR *extraout_ECX_71;
  WCHAR *extraout_ECX_72;
  WCHAR *extraout_ECX_73;
  WCHAR *extraout_ECX_74;
  WCHAR *extraout_ECX_75;
  WCHAR *extraout_ECX_76;
  WCHAR *extraout_ECX_77;
  WCHAR *extraout_ECX_78;
  WCHAR *extraout_ECX_79;
  WCHAR *extraout_ECX_80;
  WCHAR *extraout_ECX_81;
  undefined4 extraout_ECX_82;
  undefined4 uVar22;
  WCHAR *extraout_ECX_83;
  WCHAR *extraout_ECX_84;
  WCHAR *extraout_ECX_85;
  WCHAR *extraout_ECX_86;
  WCHAR *extraout_ECX_87;
  WCHAR *extraout_ECX_88;
  WCHAR *extraout_ECX_89;
  WCHAR *extraout_ECX_90;
  WCHAR *extraout_ECX_91;
  WCHAR *extraout_ECX_92;
  WCHAR *extraout_ECX_93;
  undefined4 extraout_ECX_94;
  WCHAR *extraout_ECX_95;
  WCHAR *extraout_ECX_96;
  WCHAR *extraout_ECX_97;
  WCHAR *extraout_ECX_98;
  WCHAR *extraout_ECX_99;
  WCHAR *extraout_ECX_x00100;
  uint uVar23;
  undefined1 *puVar24;
  undefined2 *puVar25;
  byte *pbVar26;
  uint *puVar27;
  WCHAR *pWVar28;
  WCHAR *pWVar29;
  WCHAR *pWVar30;
  WCHAR *pWVar31;
  byte *pbVar32;
  bool bVar33;
  float10 fVar34;
  float10 fVar35;
  undefined8 uVar36;
  WCHAR *local_7c;
  WCHAR *local_78;
  WCHAR *local_74;
  WCHAR *local_70;
  WCHAR *local_68;
  WCHAR *local_64;
  WCHAR *local_60;
  WCHAR *local_5c;
  WCHAR *local_58;
  WCHAR *local_54;
  WCHAR *local_50;
  int local_4c;
  WCHAR *local_48;
  WCHAR *local_40;
  uint *local_3c;
  int local_38;
  WCHAR *local_34;
  WCHAR *local_30;
  WCHAR *local_2c;
  byte local_25 [5];
  uint local_20;
  undefined4 local_1c;
  uint local_18;
  undefined4 local_14;
  
  local_3c = (uint *)0x0;
  local_38 = 0;
  local_34 = (WCHAR *)0x0;
  local_30 = (WCHAR *)0x0;
  local_20 = 0;
  local_1c = 0;
  if ((param_1 == (WCHAR *)0x0) || (*(int *)param_1 == 0 || param_2 == (byte *)0x0)) {
    piVar15 = _errno();
    *piVar15 = 0x16;
    return -1;
  }
  plVar11 = localeconv();
  pbVar3 = (byte *)plVar11->decimal_point;
  plVar11 = localeconv();
  pWVar28 = (WCHAR *)plVar11->thousands_sep;
  local_58 = pWVar28;
  if ((pWVar28 != (WCHAR *)0x0) && (local_58 = (WCHAR *)0x0, (byte)*pWVar28 != 0)) {
    local_58 = pWVar28;
  }
  bVar10 = *param_2;
  if (bVar10 == 0) {
    local_4c = 0;
    pWVar28 = (WCHAR *)0x0;
    goto LAB_004058dd;
  }
  local_40 = (WCHAR *)0x0;
  pWVar28 = (WCHAR *)0x0;
  local_4c = 0;
  local_64 = param_3;
  local_60 = (WCHAR *)0x0;
  local_50 = (WCHAR *)0x0;
  local_70 = (WCHAR *)0x0;
  local_68 = (WCHAR *)0x0;
LAB_00405815:
  if ((char)bVar10 < '\0') {
    sVar14 = strlen((char *)param_2);
    iVar12 = FUN_00410ad0(param_2,sVar14,&local_20);
    if (iVar12 < 1) goto LAB_0040581d;
    pbVar26 = param_2 + iVar12;
    pWVar31 = extraout_ECX_02;
    while ((pWVar28 = (WCHAR *)FUN_004056b0(pWVar31,&local_38), pWVar28 != (WCHAR *)0xffffffff &&
           (pWVar28 == (WCHAR *)(uint)*param_2))) {
      param_2 = param_2 + 1;
      pWVar31 = extraout_ECX_03;
      if (param_2 == pbVar26) goto code_r0x00405a10;
    }
    if ((param_1[0x802] & L'\x01') == L'\0') {
      ungetc((int)pWVar28,*(FILE **)param_1);
      local_74 = extraout_ECX_60;
    }
    else {
      iVar12 = *(int *)(param_1 + 0x804);
      *(WCHAR **)(param_1 + iVar12 * 2 + 2) = pWVar28;
      *(int *)(param_1 + 0x804) = iVar12 + 1;
      local_74 = param_1;
    }
    puVar27 = local_3c;
    if (local_4c + 1U < 2) goto LAB_00405e60;
    while (puVar27 != (uint *)0x0) {
      puVar4 = (uint *)puVar27[1];
      free(puVar27);
      puVar27 = puVar4;
    }
    goto LAB_004058c1;
  }
LAB_0040581d:
  bVar10 = *param_2;
  pbVar26 = param_2 + 1;
  if (bVar10 == 0x25) {
    iVar12 = isdigit((uint)param_2[1]);
    if (iVar12 != 0) {
      pbVar32 = param_2 + 2;
      local_74 = (WCHAR *)(param_2[1] - 0x30);
      while( true ) {
        iVar12 = isdigit((uint)*pbVar32);
        bVar10 = *pbVar32;
        if (iVar12 == 0) break;
        pbVar32 = pbVar32 + 1;
        local_74 = (WCHAR *)((bVar10 - 0x30) + (int)local_74 * 10);
      }
      if (bVar10 == 0x24) {
        pbVar26 = pbVar32 + 1;
        goto LAB_00405a4c;
      }
    }
    local_74 = (WCHAR *)0x0;
LAB_00405a4c:
    local_5c = (WCHAR *)0x0;
LAB_00405a7a:
    bVar10 = *pbVar26;
    if (bVar10 == 0x2a) {
      local_5c = (WCHAR *)((uint)local_5c | 0x80);
      goto LAB_00405a77;
    }
    if (bVar10 == 0x27) {
      if (local_58 == (WCHAR *)0x0) {
        do {
          bVar10 = pbVar26[1];
          if (bVar10 == 0x2a) {
            bVar10 = pbVar26[2];
            local_5c = (WCHAR *)((uint)local_5c | 0x80);
          }
          else {
            if (bVar10 != 0x27) goto LAB_00405aaf;
            bVar10 = pbVar26[2];
          }
          if (bVar10 == 0x2a) goto LAB_00405b52;
          pbVar26 = pbVar26 + 2;
        } while (bVar10 == 0x27);
      }
      else {
        do {
          bVar10 = pbVar26[1];
          if (bVar10 == 0x2a) {
            bVar10 = pbVar26[2];
            local_5c = (WCHAR *)((uint)local_5c | 0x180);
          }
          else {
            local_5c = (WCHAR *)((uint)local_5c | 0x100);
            if (bVar10 != 0x27) goto LAB_00405aaf;
            bVar10 = pbVar26[2];
          }
          if (bVar10 == 0x2a) goto LAB_00405b52;
          pbVar26 = pbVar26 + 2;
        } while (bVar10 == 0x27);
      }
    }
    if (bVar10 == 0x49) goto LAB_00405a60;
    goto LAB_00405ab6;
  }
  iVar12 = isspace((int)(uint)bVar10);
  param_2 = pbVar26;
  if (iVar12 != 0) {
    local_40 = (WCHAR *)0x1;
    pWVar31 = extraout_ECX;
    goto LAB_00405902;
  }
  pWVar28 = (WCHAR *)FUN_004056b0(extraout_ECX,&local_38);
  if (pWVar28 != (WCHAR *)0xffffffff) {
    pWVar31 = extraout_ECX_00;
    if (local_40 != (WCHAR *)0x0) {
      iVar12 = isspace((int)pWVar28);
      pWVar31 = extraout_ECX_05;
      if (iVar12 != 0) {
        while (pWVar28 = (WCHAR *)FUN_004056b0(pWVar31,&local_38), pWVar28 != (WCHAR *)0xffffffff) {
          iVar12 = isspace((int)pWVar28);
          pWVar31 = extraout_ECX_06;
          if (iVar12 == 0) goto LAB_004067a6;
        }
        local_74 = extraout_ECX_07;
        puVar27 = local_3c;
        if (local_4c + 1U < 2) goto LAB_00405e60;
        while (puVar27 != (uint *)0x0) {
          puVar4 = (uint *)puVar27[1];
          free(puVar27);
          puVar27 = puVar4;
        }
        goto LAB_004058c1;
      }
    }
    goto LAB_00405867;
  }
  local_74 = extraout_ECX_00;
  puVar27 = local_3c;
  if (local_4c + 1U < 2) goto LAB_00405e60;
  while (puVar27 != (uint *)0x0) {
    puVar4 = (uint *)puVar27[1];
    free(puVar27);
    puVar27 = puVar4;
  }
  goto LAB_004058c1;
code_r0x00405a10:
  goto LAB_00405902;
LAB_00405aaf:
  pbVar26 = pbVar26 + 1;
  if (bVar10 != 0x49) goto LAB_00405ab6;
LAB_00405a60:
  if (pbVar26[1] == 0x36) {
    if (pbVar26[2] == 0x34) {
      local_5c = (WCHAR *)((uint)local_5c | 0xc);
      pbVar26 = pbVar26 + 2;
      goto LAB_00405a77;
    }
  }
  else if ((pbVar26[1] == 0x33) && (pbVar26[2] == 0x32)) {
    local_5c = (WCHAR *)((uint)local_5c | 4);
    pbVar26 = pbVar26 + 2;
    goto LAB_00405a77;
  }
  local_5c = (WCHAR *)((uint)local_5c | 4);
LAB_00405a77:
  pbVar26 = pbVar26 + 1;
  goto LAB_00405a7a;
LAB_00405b52:
  pbVar26 = pbVar26 + 2;
  local_5c = (WCHAR *)((uint)local_5c | 0x80);
  goto LAB_00405a77;
LAB_00405ab6:
  pWVar31 = (WCHAR *)0x0;
  while( true ) {
    iVar12 = isdigit((uint)*pbVar26);
    bVar10 = *pbVar26;
    if (iVar12 == 0) break;
    pbVar26 = pbVar26 + 1;
    pWVar31 = (WCHAR *)((bVar10 - 0x30) + (int)pWVar31 * 10);
  }
  pWVar30 = (WCHAR *)0xffffffff;
  if (pWVar31 != (WCHAR *)0x0) {
    pWVar30 = pWVar31;
  }
  if (bVar10 == 0) {
    local_74 = extraout_ECX_04;
    puVar27 = local_3c;
    if (local_4c != -1) goto joined_r0x004067fd;
    goto LAB_00405e60;
  }
  pWVar31 = extraout_ECX_04;
  local_54 = pWVar30;
  switch(bVar10 - 0x4c & 0xff) {
  case 0:
  case 0x25:
    bVar10 = pbVar26[1];
    local_5c = (WCHAR *)((uint)local_5c | 0xc);
    pbVar26 = pbVar26 + 1;
    break;
  case 1:
  case 2:
  case 3:
  case 4:
  case 5:
  case 6:
  case 7:
  case 8:
  case 9:
  case 10:
  case 0xb:
  case 0xc:
  case 0xd:
  case 0xe:
  case 0xf:
  case 0x10:
  case 0x11:
  case 0x12:
  case 0x13:
  case 0x14:
  case 0x16:
  case 0x17:
  case 0x18:
  case 0x19:
  case 0x1a:
  case 0x1b:
  case 0x1d:
  case 0x1f:
  case 0x22:
  case 0x23:
  case 0x24:
  case 0x26:
  case 0x27:
  case 0x29:
  case 0x2a:
  case 0x2b:
  case 0x2c:
  case 0x2d:
    break;
  case 0x15:
    bVar1 = pbVar26[1];
    pWVar31 = (WCHAR *)(bVar1 & 0xfffffff7);
    if (((char)pWVar31 == 'S') || (bVar1 == 0x73)) {
      local_5c = (WCHAR *)((uint)local_5c | 0x200);
      pbVar26 = pbVar26 + 1;
      bVar10 = bVar1;
      goto switchD_00405b00_default;
    }
    goto LAB_00406078;
  case 0x1c:
    bVar10 = pbVar26[1];
    if (bVar10 == 0x68) {
      bVar10 = pbVar26[2];
      local_5c = (WCHAR *)((uint)local_5c | 1);
      pbVar26 = pbVar26 + 2;
    }
    else {
      local_5c = (WCHAR *)((uint)local_5c | 2);
      pbVar26 = pbVar26 + 1;
    }
    break;
  case 0x1e:
    bVar10 = pbVar26[1];
    local_5c = (WCHAR *)((uint)local_5c | 8);
    pbVar26 = pbVar26 + 1;
    break;
  case 0x20:
    bVar10 = pbVar26[1];
    if (bVar10 == 0x6c) {
      bVar10 = pbVar26[2];
      local_5c = (WCHAR *)((uint)local_5c | 0xc);
      pbVar26 = pbVar26 + 2;
    }
    else {
      local_5c = (WCHAR *)((uint)local_5c | 4);
      pbVar26 = pbVar26 + 1;
    }
    break;
  case 0x21:
    bVar10 = pbVar26[1];
    if (bVar10 == 0x6c) {
      bVar10 = pbVar26[2];
      local_5c = (WCHAR *)((uint)local_5c | 0x404);
      pbVar26 = pbVar26 + 2;
    }
    else {
      local_5c = (WCHAR *)((uint)local_5c | 0x400);
      pbVar26 = pbVar26 + 1;
    }
    break;
  case 0x28:
  case 0x2e:
    local_5c = (WCHAR *)((uint)local_5c | 4);
    bVar10 = pbVar26[1];
    pbVar26 = pbVar26 + 1;
    break;
  default:
    goto switchD_00405b00_default;
  }
  if (bVar10 == 0) {
    local_74 = extraout_ECX_04;
    puVar27 = local_3c;
    if (local_4c != -1) goto joined_r0x00407c71;
    goto LAB_00405e60;
  }
switchD_00405b00_default:
  if (local_40 != (WCHAR *)0x0) {
LAB_00406078:
    piVar15 = _errno();
    iVar12 = *piVar15;
    piVar15 = _errno();
    *piVar15 = 0;
    uVar22 = extraout_ECX_14;
    if (pWVar28 != (WCHAR *)0xffffffff) {
      do {
        pWVar28 = (WCHAR *)FUN_004056b0(uVar22,&local_38);
        if (pWVar28 == (WCHAR *)0xffffffff) goto LAB_004060b4;
        iVar17 = isspace((int)pWVar28);
        uVar22 = extraout_ECX_41;
      } while (iVar17 != 0);
      piVar15 = _errno();
      *piVar15 = iVar12;
      iVar12 = local_38 + -1;
      if ((param_1[0x802] & L'\x01') == L'\0') {
        ungetc((int)pWVar28,*(FILE **)param_1);
        pWVar31 = extraout_ECX_61;
        local_38 = iVar12;
      }
      else {
        iVar17 = *(int *)(param_1 + 0x804);
        *(WCHAR **)(param_1 + iVar17 * 2 + 2) = pWVar28;
        *(int *)(param_1 + 0x804) = iVar17 + 1;
        pWVar31 = param_1;
        local_38 = iVar12;
      }
      goto LAB_0040683d;
    }
LAB_004060b4:
    piVar15 = _errno();
    if (*piVar15 != 4) {
      iVar17 = isspace(-1);
      if (iVar17 == 0) goto LAB_00406826;
      goto LAB_004060b4;
    }
    local_74 = extraout_ECX_15;
    puVar27 = local_3c;
    if (local_4c + 1U < 2) goto LAB_00405e60;
    while (puVar27 != (uint *)0x0) {
      puVar4 = (uint *)puVar27[1];
      free(puVar27);
      puVar27 = puVar4;
    }
    goto LAB_004058c1;
  }
  if (((bVar10 & 0xdf) == 0x43) || (bVar10 == 0x5b)) {
    param_2 = pbVar26 + 1;
    if (bVar10 == 99) goto LAB_00405ed8;
    if ((char)bVar10 < 'T') goto switchD_00406867_caseD_43;
    uVar13 = 8;
    bVar10 = 0x5b;
LAB_0040619a:
    if ((uVar13 & 0x1401) != 0) goto LAB_00406452;
    if ((uVar13 & 8) == 0) goto switchD_00406867_caseD_26;
    pWVar31 = (WCHAR *)((uint)local_5c & 0x80);
    if (((uint)local_5c & 4) == 0) {
      if (pWVar31 == (WCHAR *)0x0) {
        if (((uint)local_5c & 0x600) != 0) {
          if (local_74 == (WCHAR *)0x0) {
            local_50 = *(WCHAR **)local_64;
            local_64 = local_64 + 2;
          }
          else {
            local_50 = param_3 + (int)local_74 * 2 + -2;
            if (local_74 == (WCHAR *)0x1) {
              local_50 = param_3;
            }
            local_50 = *(WCHAR **)local_50;
          }
          if (local_50 == (WCHAR *)0x0) goto LAB_0040968a;
          local_70 = malloc(100);
          *(WCHAR **)local_50 = local_70;
          puVar27 = local_3c;
          pWVar28 = local_70;
          goto joined_r0x004073f2;
        }
        if (local_74 == (WCHAR *)0x0) {
          local_70 = *(WCHAR **)local_64;
          local_64 = local_64 + 2;
          pWVar28 = local_70;
        }
        else {
          local_70 = param_3 + (int)local_74 * 2 + -2;
          if (local_74 == (WCHAR *)0x1) {
            local_70 = param_3;
          }
          local_70 = *(WCHAR **)local_70;
          pWVar28 = local_70;
        }
joined_r0x004081d1:
        if (pWVar28 == (WCHAR *)0x0) goto LAB_004081d7;
      }
    }
    else if (pWVar31 == (WCHAR *)0x0) {
      if (((uint)local_5c & 0x600) == 0) {
        if (local_74 == (WCHAR *)0x0) {
          local_60 = *(WCHAR **)local_64;
          local_64 = local_64 + 2;
          pWVar28 = local_60;
        }
        else {
          local_60 = param_3 + (int)local_74 * 2 + -2;
          if (local_74 == (WCHAR *)0x1) {
            local_60 = param_3;
          }
          local_60 = *(WCHAR **)local_60;
          pWVar28 = local_60;
        }
        goto joined_r0x004081d1;
      }
      if (local_74 == (WCHAR *)0x0) {
        local_50 = *(WCHAR **)local_64;
        local_64 = local_64 + 2;
      }
      else {
        local_50 = param_3 + (int)local_74 * 2 + -2;
        if (local_74 == (WCHAR *)0x1) {
          local_50 = param_3;
        }
        local_50 = *(WCHAR **)local_50;
      }
      if (local_50 == (WCHAR *)0x0) {
LAB_0040968a:
        iVar12 = FUN_00405560((undefined4 *)0x0,(int *)&local_3c,&local_30);
        return iVar12;
      }
      local_60 = malloc(200);
      *(WCHAR **)local_50 = local_60;
      puVar27 = local_3c;
      pWVar28 = local_60;
joined_r0x004073f2:
      local_3c = puVar27;
      if (pWVar28 == (WCHAR *)0x0) {
        iVar12 = FUN_00405560((undefined4 *)local_50,(int *)&local_3c,&local_30);
        return iVar12;
      }
      if (puVar27 == (uint *)0x0) {
LAB_00406238:
        local_3c = malloc(0x88);
        uVar23 = 0;
        uVar13 = 1;
        *local_3c = 0;
        local_3c[1] = (uint)puVar27;
      }
      else {
        uVar23 = *puVar27;
        uVar13 = uVar23 + 1;
        if (0x1f < uVar23) goto LAB_00406238;
      }
      *local_3c = uVar13;
      local_3c[uVar23 + 2] = (uint)local_50;
      local_68 = (WCHAR *)0x64;
    }
    pWVar29 = local_50;
    bVar10 = pbVar26[1];
    if (bVar10 == 0x5e) {
      param_2 = pbVar26 + 2;
    }
    pWVar16 = (WCHAR *)0x7fffffff;
    if (-1 < (int)pWVar30) {
      pWVar16 = pWVar30;
    }
    if (local_34 < (WCHAR *)0x100) {
      local_34 = (WCHAR *)0x100;
      if (local_30 != (WCHAR *)0x0) {
        free(local_30);
      }
      local_30 = malloc(0x100);
    }
    pWVar30 = local_30;
    memset(local_30,0,0x100);
    iVar12 = local_38;
    bVar1 = *param_2;
    local_74 = extraout_ECX_16;
    if ((bVar1 == 0x5d) || (bVar1 == 0x2d)) {
      *(byte *)((int)pWVar30 + (int)(char)bVar1) = 1;
      param_2 = param_2 + 1;
      bVar1 = *param_2;
    }
joined_r0x004062f0:
    while( true ) {
      if (bVar1 == 0) {
        puVar27 = local_3c;
        if (local_4c != -1) {
          while (puVar27 != (uint *)0x0) {
            puVar4 = (uint *)puVar27[1];
            free(puVar27);
            puVar27 = puVar4;
          }
          if (local_50 != (WCHAR *)0x0) {
            free(*(void **)local_50);
            local_50[0] = L'\0';
            local_50[1] = L'\0';
          }
          free(pWVar30);
          return local_4c;
        }
        goto LAB_00405e60;
      }
      param_2 = param_2 + 1;
      if (bVar1 == 0x5d) break;
      while( true ) {
        uVar13 = (uint)bVar1;
        if (((bVar1 != 0x2d) || (bVar1 = *param_2, bVar1 == 0)) || (bVar1 == 0x5d))
        goto LAB_00406300;
        bVar2 = param_2[-2];
        local_74 = (WCHAR *)(uint)bVar2;
        if (bVar1 < bVar2) goto LAB_00406300;
        if (bVar2 < bVar1) break;
        param_2 = param_2 + 1;
      }
      pbVar26 = (byte *)((int)local_74 + (int)pWVar30);
      local_74 = (WCHAR *)((int)local_74 - (int)pbVar26);
      do {
        *pbVar26 = 1;
        pbVar26 = pbVar26 + 1;
        bVar1 = *param_2;
      } while ((byte)((char)local_74 + (char)pbVar26) < bVar1);
    }
    if (((uint)local_5c & 4) == 0) {
      pWVar28 = (WCHAR *)FUN_004056b0(local_74,&local_38);
      if (pWVar28 == (WCHAR *)0xffffffff) {
LAB_004091f0:
        iVar12 = FUN_00405560((undefined4 *)local_50,(int *)&local_3c,&local_30);
        return iVar12;
      }
      do {
        if ((bool)*(byte *)((int)pWVar30 + (int)pWVar28) == (bVar10 == 0x5e)) {
          iVar17 = local_38 + -1;
          if ((param_1[0x802] & L'\x01') == L'\0') {
            ungetc((int)pWVar28,*(FILE **)param_1);
            pWVar21 = extraout_ECX_89;
            local_38 = iVar17;
          }
          else {
            iVar5 = *(int *)(param_1 + 0x804);
            *(WCHAR **)(param_1 + iVar5 * 2 + 2) = pWVar28;
            *(int *)(param_1 + 0x804) = iVar5 + 1;
            pWVar21 = param_1;
            local_38 = iVar17;
          }
          goto LAB_00407ff7;
        }
        pWVar21 = pWVar31;
        if (pWVar31 == (WCHAR *)0x0) {
          *(byte *)local_70 = (byte)pWVar28;
          local_70 = (WCHAR *)((int)local_70 + 1);
          if ((((uint)local_5c & 0x600) == 0) ||
             (pWVar21 = *(WCHAR **)local_50, local_70 != (WCHAR *)((int)local_68 + (int)pWVar21))) {
          }
          else {
            pWVar18 = (WCHAR *)((int)local_68 * 2);
            while (pvVar20 = realloc(pWVar21,(size_t)pWVar18), pvVar20 == (void *)0x0) {
              if (pWVar18 <= (WCHAR *)((int)local_68 + 1)) {
                if (((uint)local_5c & 0x400) == 0) {
                  local_50 = (WCHAR *)0x0;
                  *(byte *)(*(int *)pWVar29 + -1 + (int)local_68) = 0;
                }
                goto LAB_00409084;
              }
              pWVar21 = *(WCHAR **)local_50;
              pWVar18 = (WCHAR *)((int)local_68 + 1);
            }
            *(void **)local_50 = pvVar20;
            local_70 = (WCHAR *)((int)pvVar20 + (int)local_68);
            pWVar21 = local_50;
            local_68 = pWVar18;
          }
        }
        pWVar16 = (WCHAR *)((int)pWVar16 + -1);
        if (pWVar16 == (WCHAR *)0x0) break;
        pWVar28 = (WCHAR *)FUN_004056b0(pWVar21,&local_38);
        pWVar21 = extraout_ECX_64;
      } while (pWVar28 != (WCHAR *)0xffffffff);
LAB_00407ff7:
      pWVar29 = pWVar31;
      if (local_38 != iVar12) {
joined_r0x00408007:
        pWVar31 = pWVar21;
        local_40 = (WCHAR *)0x0;
        if (pWVar29 == (WCHAR *)0x0) {
          *(byte *)local_70 = 0;
          local_70 = (WCHAR *)((int)local_70 + 1);
          if (local_50 != (WCHAR *)0x0) {
            pvVar20 = *(void **)local_50;
            if (pvVar20 != (void *)0x0) {
              if (local_68 != (WCHAR *)((int)local_70 - (int)pvVar20)) {
                pvVar20 = realloc(pvVar20,(size_t)((int)local_70 - (int)pvVar20));
                pWVar31 = extraout_ECX_39;
                if (pvVar20 != (void *)0x0) {
                  *(void **)local_50 = pvVar20;
                  pWVar31 = local_50;
                }
              }
            }
          }
          local_4c = local_4c + 1;
          local_40 = (WCHAR *)0x0;
          local_50 = (WCHAR *)0x0;
        }
        goto LAB_00405902;
      }
    }
    else {
      pWVar28 = (WCHAR *)FUN_004056b0(local_74,&local_38);
      if (pWVar28 == (WCHAR *)0xffffffff) goto LAB_004091f0;
      local_18 = 0;
      local_14 = 0;
      local_40 = (WCHAR *)0x0;
      pWVar21 = extraout_ECX_48;
      do {
        if ((bool)*(byte *)((int)pWVar30 + (int)pWVar28) == (bVar10 == 0x5e)) {
          iVar17 = local_38 + -1;
          if ((param_1[0x802] & L'\x01') == L'\0') {
            ungetc((int)pWVar28,*(FILE **)param_1);
            local_38 = iVar17;
          }
          else {
            iVar5 = *(int *)(param_1 + 0x804);
            *(WCHAR **)(param_1 + iVar5 * 2 + 2) = pWVar28;
            *(int *)(param_1 + 0x804) = iVar5 + 1;
            local_38 = iVar17;
          }
          goto LAB_004082e4;
        }
        if (pWVar31 == (WCHAR *)0x0) {
          local_25[0] = (byte)pWVar28;
          iVar17 = FUN_00410a80(local_60,local_25,1,&local_18);
          if (iVar17 != -2) {
            local_60 = local_60 + 1;
            if (((uint)local_5c & 0x600) == 0) {
              local_40 = (WCHAR *)0x0;
              pWVar21 = extraout_ECX_50;
            }
            else {
              local_40 = (WCHAR *)0x0;
              pWVar21 = *(WCHAR **)local_50;
              pWVar18 = (WCHAR *)((int)local_68 * 2);
              if (local_60 == (WCHAR *)((int)pWVar18 + (int)pWVar21)) {
                local_40 = pWVar18;
                while( true ) {
                  pWVar9 = local_40;
                  pvVar20 = realloc(pWVar21,(int)local_40 * 2);
                  if (pvVar20 != (void *)0x0) break;
                  if (local_40 <= (WCHAR *)((int)local_68 + 1)) {
                    if (((uint)local_5c & 0x400) == 0) {
                      local_50 = (WCHAR *)0x0;
                      pbVar3 = (byte *)(*(int *)pWVar29 + -2 + (int)pWVar18);
                      pbVar3[0] = 0;
                      pbVar3[1] = 0;
                    }
                    goto LAB_00409084;
                  }
                  pWVar21 = *(WCHAR **)local_50;
                  local_40 = (WCHAR *)((int)local_68 + 1);
                }
                *(void **)local_50 = pvVar20;
                pWVar21 = (WCHAR *)((int)pWVar18 + (int)pvVar20);
                local_40 = (WCHAR *)0x0;
                local_68 = pWVar9;
                local_60 = pWVar21;
              }
            }
            goto LAB_00407688;
          }
          local_40 = (WCHAR *)((int)local_40 + 1);
          pWVar21 = extraout_ECX_50;
        }
        else {
LAB_00407688:
          pWVar16 = (WCHAR *)((int)pWVar16 + -1);
          if ((int)pWVar16 < 1) break;
        }
        pWVar28 = (WCHAR *)FUN_004056b0(pWVar21,&local_38);
        pWVar21 = extraout_ECX_49;
      } while (pWVar28 != (WCHAR *)0xffffffff);
LAB_004082e4:
      if (local_40 == (WCHAR *)0x0) {
        if (local_38 != iVar12) {
          local_40 = (WCHAR *)0x0;
          if (pWVar31 == (WCHAR *)0x0) {
            *local_60 = L'\0';
            local_60 = local_60 + 1;
            if (local_50 != (WCHAR *)0x0) {
              pvVar20 = *(void **)local_50;
              if (pvVar20 != (void *)0x0) {
                pWVar31 = (WCHAR *)((int)local_68 * 2);
                if ((WCHAR *)((int)local_68 * 2) != (WCHAR *)((int)local_60 - (int)pvVar20)) {
                  pvVar20 = realloc(pvVar20,(size_t)((int)local_60 - (int)pvVar20));
                  pWVar31 = extraout_ECX_68;
                  if (pvVar20 != (void *)0x0) {
                    *(void **)local_50 = pvVar20;
                    pWVar31 = local_50;
                  }
                }
              }
            }
            local_4c = local_4c + 1;
            local_40 = (WCHAR *)0x0;
            local_50 = (WCHAR *)0x0;
          }
          goto LAB_00405902;
        }
      }
      else {
        piVar15 = _errno();
        *piVar15 = 0x2a;
      }
    }
LAB_004081d7:
    iVar12 = FUN_00405560((undefined4 *)local_50,(int *)&local_3c,&local_30);
    return iVar12;
  }
  if (bVar10 != 0x6e) goto LAB_00406078;
  param_2 = pbVar26 + 1;
  pWVar31 = (WCHAR *)0x5;
LAB_00405bfb:
  if ((1 << ((byte)pWVar31 & 0x1f) & 0x90c1U) != 0) {
LAB_00406452:
    switch(bVar10) {
    case 0x58:
    case 0x78:
      local_78 = (WCHAR *)0x10;
      break;
    default:
switchD_0040645d_caseD_59:
      local_78 = (WCHAR *)0x2;
      break;
    case 100:
      local_5c = (WCHAR *)((uint)local_5c | 0x10);
      local_78 = (WCHAR *)0xa;
      break;
    case 0x69:
      local_5c = (WCHAR *)((uint)local_5c | 0x10);
      local_78 = (WCHAR *)0x0;
      break;
    case 0x6f:
      local_78 = (WCHAR *)0x8;
      break;
    case 0x70:
      local_78 = (WCHAR *)0x10;
      local_5c = (WCHAR *)((uint)local_5c & 0xfffffff1 | 0x24);
      break;
    case 0x75:
      local_78 = (WCHAR *)0xa;
    }
    pWVar28 = (WCHAR *)FUN_004056b0(pWVar31,&local_38);
    pWVar31 = local_30;
    if (pWVar28 == (WCHAR *)0xffffffff) {
      local_74 = extraout_ECX_17;
      puVar27 = local_3c;
      if (1 < local_4c + 1U) goto joined_r0x00408f17;
      goto LAB_00405e60;
    }
    local_7c = (WCHAR *)0x0;
    bVar33 = true;
    if (((uint)((int)pWVar28 - 0x2bU) & 0xfffffffd) == 0) {
      pWVar29 = extraout_ECX_17;
      pWVar16 = local_30;
      if (local_34 == (WCHAR *)0x0) {
        if (local_30 == (WCHAR *)0x0) {
          pWVar16 = malloc(0x100);
          pWVar29 = extraout_ECX_79;
          if (pWVar16 == (WCHAR *)0x0) goto LAB_00408c89;
        }
        else {
          pWVar16 = realloc(local_30,0x100);
          pWVar29 = extraout_ECX_62;
          if (pWVar16 == (WCHAR *)0x0) goto LAB_00408c81;
        }
        local_34 = (WCHAR *)0x100;
      }
      *(byte *)pWVar16 = (byte)pWVar28;
      if (0 < (int)pWVar30) {
        local_54 = (WCHAR *)((int)pWVar30 + -1);
      }
      bVar33 = pWVar30 != (WCHAR *)0x1;
      local_30 = pWVar16;
      pWVar28 = (WCHAR *)FUN_004056b0(pWVar29,&local_38);
      local_7c = (WCHAR *)0x1;
    }
    pWVar31 = local_30;
    pWVar30 = local_78;
    if ((pWVar28 == (WCHAR *)0x30) && (bVar33)) {
      pWVar29 = (WCHAR *)((int)local_7c + 1);
      if ((int)local_54 < 1) {
        if (local_7c == local_34) goto LAB_004064d9;
        *(byte *)((int)local_30 + (int)local_7c) = 0x30;
        pWVar28 = (WCHAR *)FUN_004056b0(local_54,&local_38);
      }
      else {
        pWVar28 = (WCHAR *)((int)local_54 + -1);
        local_54 = pWVar28;
        if (local_7c == local_34) {
LAB_004064d9:
          if (local_30 == (WCHAR *)0x0) {
            pWVar16 = malloc(0x100);
            pWVar28 = extraout_ECX_77;
            if (pWVar16 != (WCHAR *)0x0) goto LAB_004064f9;
          }
          else {
            pWVar16 = realloc(local_30,0x100);
            pWVar28 = extraout_ECX_18;
            if (pWVar16 == (WCHAR *)0x0) {
              free(pWVar31);
              pWVar28 = extraout_ECX_88;
              pWVar31 = (WCHAR *)0x0;
            }
            else {
LAB_004064f9:
              local_34 = (WCHAR *)0x100;
              pWVar31 = pWVar16;
            }
          }
        }
        *(byte *)((int)pWVar31 + (int)local_7c) = 0x30;
        local_30 = pWVar31;
        pWVar28 = (WCHAR *)FUN_004056b0(pWVar28,&local_38);
        if (local_54 == (WCHAR *)0x0) {
          pWVar31 = (WCHAR *)0x8;
          if (local_78 != (WCHAR *)0x0) {
            pWVar31 = local_78;
          }
          local_7c = pWVar29;
          local_78 = pWVar31;
          goto LAB_0040653b;
        }
      }
      iVar12 = tolower((int)pWVar28);
      if (iVar12 == 0x78) {
        pWVar30 = extraout_ECX_67;
        if (((uint)local_78 & 0xffffffef) == 0) {
          pWVar31 = (WCHAR *)((int)local_54 + -1);
          if ((int)local_54 < 1) {
            pWVar31 = local_54;
          }
          pWVar28 = (WCHAR *)FUN_004056b0(local_54,&local_38);
          local_78 = (WCHAR *)0x10;
          pWVar30 = extraout_ECX_81;
          local_54 = pWVar31;
        }
      }
      else {
        pWVar31 = (WCHAR *)0x8;
        if (local_78 != (WCHAR *)0x0) {
          pWVar31 = local_78;
        }
        local_78 = pWVar31;
      }
      local_7c = pWVar29;
      if ((local_54 != (WCHAR *)0x0) && (pWVar28 != (WCHAR *)0xffffffff)) {
LAB_00407867:
        if (local_78 == (WCHAR *)0x10) {
          iVar12 = isxdigit((int)pWVar28);
          pWVar30 = extraout_ECX_53;
          if (iVar12 != 0) {
LAB_004077ea:
            pWVar31 = local_7c;
            local_7c = (WCHAR *)((int)local_7c + 1);
LAB_004077f7:
            pWVar29 = local_30;
            if (pWVar31 == local_34) {
              pWVar16 = (WCHAR *)((int)pWVar31 * 2);
              if (pWVar16 < (WCHAR *)0x100) {
                pWVar16 = (WCHAR *)0x100;
              }
              if (local_30 == (WCHAR *)0x0) {
                pWVar21 = malloc((size_t)pWVar16);
                pWVar30 = extraout_ECX_57;
                if (pWVar21 != (WCHAR *)0x0) goto LAB_00407832;
              }
              else {
                pWVar21 = realloc(local_30,(size_t)pWVar16);
                pWVar30 = extraout_ECX_52;
                if (pWVar21 == (WCHAR *)0x0) {
                  free(pWVar29);
                  pWVar30 = extraout_ECX_58;
                  pWVar29 = (WCHAR *)0x0;
                }
                else {
LAB_00407832:
                  pWVar29 = pWVar21;
                  local_34 = pWVar16;
                }
              }
            }
            *(byte *)((int)pWVar29 + (int)pWVar31) = (byte)pWVar28;
            local_30 = pWVar29;
            pWVar28 = (WCHAR *)FUN_004056b0(pWVar30,&local_38);
            if (pWVar28 != (WCHAR *)0xffffffff) goto code_r0x0040785f;
          }
        }
        else {
          iVar12 = isdigit((int)pWVar28);
          if ((iVar12 != 0) &&
             (pWVar30 = extraout_ECX_51, (int)((int)pWVar28 + -0x2f) <= (int)local_78))
          goto LAB_004077ea;
          if ((local_78 == (WCHAR *)0xa) && (((uint)local_5c & 0x100) != 0)) {
            bVar10 = (byte)*local_58;
            if ((int)local_54 < 1) {
              pWVar31 = (WCHAR *)0x7fffffff;
              if (pWVar28 != (WCHAR *)(uint)bVar10) goto LAB_00407a5a;
LAB_00407947:
              pWVar29 = local_58;
              pWVar30 = pWVar31;
              do {
                local_40 = pWVar29;
                pWVar29 = (WCHAR *)((int)local_40 + 1);
                if (*(byte *)pWVar29 == 0) goto LAB_00407986;
                if (pWVar30 == (WCHAR *)0x0) {
                  if (local_58 < pWVar29) goto LAB_004085e0;
                  goto LAB_00407887;
                }
                pWVar28 = (WCHAR *)FUN_004056b0(pWVar31,&local_38);
                if (pWVar28 == (WCHAR *)0xffffffff) break;
                pWVar30 = (WCHAR *)((int)pWVar30 + -1);
                pWVar31 = extraout_ECX_55;
              } while (pWVar28 == (WCHAR *)(uint)*(byte *)pWVar29);
              if (*(byte *)pWVar29 == 0) {
LAB_00407986:
                if ((int)local_54 < 1) {
                  pWVar30 = local_54;
                }
                goto LAB_0040798f;
              }
              if (local_58 < pWVar29) {
                if (pWVar28 != (WCHAR *)0xffffffff) {
LAB_004085e0:
                  iVar12 = local_38 + -1;
                  if ((param_1[0x802] & L'\x01') == L'\0') {
                    ungetc((int)pWVar28,*(FILE **)param_1);
                    pWVar30 = extraout_ECX_95;
                    local_38 = iVar12;
                  }
                  else {
                    iVar17 = *(int *)(param_1 + 0x804);
                    *(WCHAR **)(param_1 + iVar17 * 2 + 2) = pWVar28;
                    *(int *)(param_1 + 0x804) = iVar17 + 1;
                    pWVar30 = param_1;
                    local_38 = iVar12;
                  }
                }
                if (local_58 < local_40) {
                  pWVar28 = local_40;
                  do {
                    iVar12 = local_38 + -1;
                    if ((param_1[0x802] & L'\x01') == L'\0') {
                      ungetc((uint)(byte)*pWVar28,*(FILE **)param_1);
                      pWVar30 = extraout_ECX_56;
                    }
                    else {
                      iVar17 = *(int *)(param_1 + 0x804);
                      *(uint *)(param_1 + iVar17 * 2 + 2) = (uint)(byte)*pWVar28;
                      *(int *)(param_1 + 0x804) = iVar17 + 1;
                    }
                    pWVar28 = (WCHAR *)((int)pWVar28 + -1);
                    local_38 = iVar12;
                  } while (pWVar28 != local_58);
                  local_40 = (WCHAR *)((byte *)((int)local_58 + 1) + (int)local_40 + -(int)pWVar29);
                }
                pWVar28 = (WCHAR *)(uint)(byte)*local_40;
                if (local_7c == (WCHAR *)0x0) goto LAB_00407893;
                if ((local_7c != (WCHAR *)0x1) || (((byte)*local_30 - 0x2b & 0xfd) != 0))
                goto LAB_0040655c;
                goto LAB_004078b1;
              }
            }
            else {
              pWVar31 = local_54;
              if (pWVar28 == (WCHAR *)(uint)bVar10) goto LAB_00407947;
LAB_00407a5a:
              if (bVar10 == 0) {
                pWVar30 = local_54;
LAB_0040798f:
                pWVar31 = (WCHAR *)((int)local_7c + -1);
                local_54 = pWVar30;
                goto LAB_004077f7;
              }
            }
          }
        }
        goto LAB_00407887;
      }
      goto LAB_0040653b;
    }
    pWVar31 = (WCHAR *)0xa;
    if (local_78 != (WCHAR *)0x0) {
      pWVar31 = local_78;
    }
    local_78 = pWVar31;
    if ((pWVar28 != (WCHAR *)0xffffffff) && (bVar33)) goto LAB_00407867;
    if (local_7c == (WCHAR *)0x0) goto LAB_00407893;
    goto LAB_00406540;
  }
  if ((byte)pWVar31 != 5) {
switchD_00406867_caseD_26:
    local_74 = pWVar31;
    puVar27 = local_3c;
    if (local_4c != -1) goto joined_r0x00406890;
    goto LAB_00405e60;
  }
  pWVar31 = local_5c;
  if (((uint)local_5c & 0x80) == 0) {
    if (((uint)local_5c & 8) == 0) {
      if (((uint)local_5c & 4) == 0) {
        if (((uint)local_5c & 2) == 0) {
          if (((uint)local_5c & 1) == 0) {
            local_40 = (WCHAR *)0x0;
            if (local_74 == (WCHAR *)0x0) {
              pWVar31 = local_64 + 2;
              **(int **)local_64 = local_38;
              local_64 = pWVar31;
            }
            else {
              pWVar31 = (WCHAR *)((int)local_74 + -1);
              pWVar30 = param_3 + (int)local_74 * 2 + -2;
              if (pWVar31 == (WCHAR *)0x0) {
                pWVar30 = param_3;
              }
              **(int **)pWVar30 = local_38;
            }
          }
          else {
            if (local_74 == (WCHAR *)0x0) {
              puVar24 = *(undefined1 **)local_64;
              pWVar31 = local_64 + 2;
              local_64 = pWVar31;
            }
            else {
              pWVar31 = (WCHAR *)((int)local_74 + -1);
              pWVar30 = param_3 + (int)local_74 * 2 + -2;
              if (pWVar31 == (WCHAR *)0x0) {
                pWVar30 = param_3;
              }
              puVar24 = *(undefined1 **)pWVar30;
            }
            *puVar24 = (char)local_38;
            local_40 = (WCHAR *)0x0;
          }
        }
        else {
          if (local_74 == (WCHAR *)0x0) {
            pWVar31 = *(WCHAR **)local_64;
            local_64 = local_64 + 2;
          }
          else {
            pWVar31 = param_3 + (int)local_74 * 2 + -2;
            if (local_74 == (WCHAR *)0x1) {
              pWVar31 = param_3;
            }
            pWVar31 = *(WCHAR **)pWVar31;
          }
          *pWVar31 = (WCHAR)local_38;
          local_40 = (WCHAR *)0x0;
        }
      }
      else {
        if (local_74 == (WCHAR *)0x0) {
          piVar15 = *(int **)local_64;
          pWVar31 = local_64 + 2;
          local_64 = pWVar31;
        }
        else {
          pWVar31 = (WCHAR *)((int)local_74 + -1);
          pWVar30 = param_3 + (int)local_74 * 2 + -2;
          if (pWVar31 == (WCHAR *)0x0) {
            pWVar30 = param_3;
          }
          piVar15 = *(int **)pWVar30;
        }
        *piVar15 = local_38;
        local_40 = (WCHAR *)0x0;
      }
    }
    else {
      if (local_74 == (WCHAR *)0x0) {
        piVar15 = *(int **)local_64;
        local_64 = local_64 + 2;
        pWVar31 = local_64;
      }
      else {
        pWVar31 = param_3 + (int)local_74 * 2 + -2;
        if (local_74 == (WCHAR *)0x1) {
          pWVar31 = param_3;
        }
        piVar15 = *(int **)pWVar31;
        pWVar31 = param_3;
      }
      *piVar15 = local_38;
      piVar15[1] = 0;
      local_40 = (WCHAR *)0x0;
    }
    goto LAB_00405902;
  }
  goto LAB_004067df;
joined_r0x004067fd:
  while (puVar27 != (uint *)0x0) {
    puVar4 = (uint *)puVar27[1];
    free(puVar27);
    puVar27 = puVar4;
  }
  goto LAB_004058c1;
joined_r0x00407c71:
  while (puVar27 != (uint *)0x0) {
    puVar4 = (uint *)puVar27[1];
    free(puVar27);
    puVar27 = puVar4;
  }
  goto LAB_004058c1;
LAB_00406826:
  pWVar28 = (WCHAR *)0xffffffff;
  piVar15 = _errno();
  *piVar15 = iVar12;
  pWVar31 = extraout_ECX_22;
LAB_0040683d:
  param_2 = pbVar26 + 1;
  if (bVar10 != 99) {
    if (bVar10 != 0x73) {
      if ((char)bVar10 < 'T') {
        if ((char)bVar10 < '%') goto switchD_00406867_caseD_26;
        switch(bVar10) {
        case 0x25:
          pWVar28 = (WCHAR *)FUN_004056b0(pWVar31,&local_38);
          if (pWVar28 == (WCHAR *)0xffffffff) {
            local_74 = extraout_ECX_34;
            puVar27 = local_3c;
            if (1 < local_4c + 1U) goto joined_r0x00408e38;
            goto LAB_00405e60;
          }
          pWVar31 = extraout_ECX_34;
          if (pWVar28 != (WCHAR *)0x25) {
            if ((param_1[0x802] & L'\x01') == L'\0') {
              ungetc((int)pWVar28,*(FILE **)param_1);
              local_74 = extraout_ECX_x00100;
            }
            else {
              iVar12 = *(int *)(param_1 + 0x804);
              *(WCHAR **)(param_1 + iVar12 * 2 + 2) = pWVar28;
              *(int *)(param_1 + 0x804) = iVar12 + 1;
              local_74 = param_1;
            }
            puVar27 = local_3c;
            if (local_4c != -1) goto joined_r0x00406cb0;
            goto LAB_00405e60;
          }
          goto LAB_004067df;
        default:
          goto switchD_00406867_caseD_26;
        case 0x41:
        case 0x45:
        case 0x46:
        case 0x47:
          goto switchD_00406867_caseD_41;
        case 0x42:
          goto switchD_0040645d_caseD_59;
        case 0x43:
          goto switchD_00406867_caseD_43;
        case 0x53:
          goto switchD_00406867_caseD_53;
        }
      }
      if ('g' < (char)bVar10) {
        pWVar31 = (WCHAR *)(bVar10 - 0x69);
        if (0xf < (byte)pWVar31) goto switchD_00406867_caseD_26;
        goto LAB_00405bfb;
      }
      if ((char)bVar10 < 'X') goto switchD_00406867_caseD_26;
      pWVar31 = (WCHAR *)(bVar10 - 0x58);
      uVar13 = 1 << ((byte)pWVar31 & 0x1f);
      if ((uVar13 & 0xe200) == 0) goto LAB_0040619a;
switchD_00406867_caseD_41:
      local_54 = (WCHAR *)((int)pWVar30 - (uint)(0 < (int)pWVar30));
      pWVar30 = (WCHAR *)FUN_004056b0(local_54,&local_38);
      if (pWVar30 == (WCHAR *)0xffffffff) {
        local_74 = extraout_ECX_23;
        puVar27 = local_3c;
        if (1 < local_4c + 1U) goto joined_r0x004090b7;
        goto LAB_00405e60;
      }
      if (((uint)((int)pWVar30 + -0x2b) & 0xfffffffd) == 0) {
        pWVar31 = extraout_ECX_23;
        if (local_54 == (WCHAR *)0x0) {
LAB_00408bd8:
          local_74 = pWVar31;
          puVar27 = local_3c;
          if (local_4c != -1) goto joined_r0x00408be9;
          goto LAB_00405e60;
        }
        pWVar28 = (WCHAR *)FUN_004056b0(extraout_ECX_23,&local_38);
        pWVar31 = extraout_ECX_24;
        if (pWVar28 == (WCHAR *)0xffffffff) goto LAB_00408bd8;
        local_54 = (WCHAR *)((int)local_54 - (uint)(0 < (int)local_54));
      }
      else {
        pWVar28 = pWVar30;
      }
      iVar12 = tolower((int)pWVar28);
      pWVar31 = local_30;
      if (iVar12 == 0x6e) {
        pWVar29 = extraout_ECX_25;
        pWVar16 = local_30;
        if (local_34 == (WCHAR *)0x0) {
          if (local_30 == (WCHAR *)0x0) {
            pWVar16 = malloc(0x100);
            pWVar29 = extraout_ECX_86;
            if (pWVar16 == (WCHAR *)0x0) goto LAB_00408c89;
          }
          else {
            pWVar16 = realloc(local_30,0x100);
            if (pWVar16 == (WCHAR *)0x0) {
LAB_00408c81:
              free(pWVar31);
              goto LAB_00408c89;
            }
            pWVar29 = extraout_ECX_69;
          }
          local_34 = (WCHAR *)0x100;
        }
        *(byte *)pWVar16 = (byte)pWVar28;
        pWVar21 = (WCHAR *)0x1;
        local_30 = pWVar16;
        while (local_54 != (WCHAR *)0x0) {
          pWVar28 = (WCHAR *)FUN_004056b0(pWVar29,&local_38);
          pWVar29 = extraout_ECX_70;
          if (pWVar28 == (WCHAR *)0xffffffff) break;
          iVar12 = tolower((int)pWVar28);
          pWVar31 = local_30;
          pWVar29 = extraout_ECX_71;
          if (iVar12 != (char)(byte)pWVar21[0x20cf27]) break;
          local_54 = (WCHAR *)((int)local_54 - (uint)(0 < (int)local_54));
          pWVar29 = local_54;
          if (pWVar21 == local_34) {
            if (local_30 == (WCHAR *)0x0) {
              pWVar16 = malloc(0x100);
              pWVar29 = extraout_ECX_84;
              if (pWVar16 != (WCHAR *)0x0) goto LAB_00408434;
            }
            else {
              pWVar16 = realloc(local_30,0x100);
              pWVar29 = extraout_ECX_72;
              if (pWVar16 == (WCHAR *)0x0) {
                free(pWVar31);
                pWVar29 = extraout_ECX_83;
                pWVar31 = (WCHAR *)0x0;
              }
              else {
LAB_00408434:
                local_34 = (WCHAR *)0x100;
                pWVar31 = pWVar16;
              }
            }
          }
          *(byte *)((int)pWVar31 + (int)pWVar21) = (byte)pWVar28;
          local_30 = pWVar31;
          if (pWVar21 == (WCHAR *)0x2) goto code_r0x00408450;
          pWVar21 = (WCHAR *)0x2;
        }
        local_74 = pWVar29;
        puVar27 = local_3c;
        if (local_4c == -1) goto LAB_00405e60;
        while (puVar27 != (uint *)0x0) {
          puVar4 = (uint *)puVar27[1];
          free(puVar27);
          puVar27 = puVar4;
        }
      }
      else {
        iVar12 = tolower((int)pWVar28);
        pWVar31 = local_30;
        if (iVar12 != 0x69) {
          if ((local_54 == (WCHAR *)0x0) || (pWVar28 != (WCHAR *)0x30)) {
            local_7c._0_1_ = 0x65;
            local_40 = (WCHAR *)0x0;
            goto LAB_00406982;
          }
          uVar22 = extraout_ECX_26;
          pWVar29 = local_30;
          if (local_34 == (WCHAR *)0x0) {
            if (local_30 == (WCHAR *)0x0) {
              pWVar29 = malloc(0x100);
              uVar22 = extraout_ECX_94;
              if (pWVar29 == (WCHAR *)0x0) goto LAB_00408c89;
            }
            else {
              pWVar29 = realloc(local_30,0x100);
              uVar22 = extraout_ECX_82;
              if (pWVar29 == (WCHAR *)0x0) goto LAB_00408c81;
            }
            local_34 = (WCHAR *)0x100;
          }
          *(byte *)pWVar29 = 0x30;
          local_30 = pWVar29;
          pWVar28 = (WCHAR *)FUN_004056b0(uVar22,&local_38);
          if ((int)local_54 < 1) {
            iVar12 = tolower((int)pWVar28);
            if (iVar12 == 0x78) {
              local_30 = FUN_00405610(pWVar29,(size_t *)&local_34);
              *(byte *)((int)local_30 + 1) = (byte)pWVar28;
              local_5c = (WCHAR *)((uint)local_5c & 0xfffffeff | 0x40);
              pWVar28 = (WCHAR *)FUN_004056b0(pWVar28,&local_38);
              local_7c._0_1_ = 0x70;
              local_40 = (WCHAR *)0x2;
            }
            else {
              local_7c._0_1_ = 0x65;
              local_40 = (WCHAR *)0x1;
            }
          }
          else if (((WCHAR *)((int)local_54 + -1) == (WCHAR *)0x0) ||
                  (iVar12 = tolower((int)pWVar28), iVar12 != 0x78)) {
            local_7c._0_1_ = 0x65;
            local_40 = (WCHAR *)0x1;
            local_54 = (WCHAR *)((int)local_54 + -1);
          }
          else {
            local_30 = FUN_00405610(pWVar29,(size_t *)&local_34);
            *(byte *)((int)local_30 + 1) = (byte)pWVar28;
            local_5c = (WCHAR *)((uint)local_5c & 0xfffffeff | 0x40);
            pWVar28 = (WCHAR *)FUN_004056b0(pWVar28,&local_38);
            local_54 = local_54 + -1;
            local_7c._0_1_ = 0x70;
            local_40 = (WCHAR *)0x2;
          }
LAB_00406982:
          bVar8 = false;
          bVar33 = false;
LAB_00406990:
          iVar12 = isdigit((int)pWVar28);
          pWVar31 = extraout_ECX_27;
          if (iVar12 != 0) goto LAB_00406a58;
LAB_004069a2:
          iVar12 = 0;
          if (!bVar8) {
            if (((uint)local_5c & 0x40) != 0) {
              iVar17 = isxdigit((int)pWVar28);
              pWVar31 = extraout_ECX_42;
              if (iVar17 != 0) goto LAB_00406a58;
            }
            if (local_40 == (WCHAR *)0x0) goto LAB_004069da;
            iVar17 = tolower((int)pWVar28);
            pWVar29 = local_30;
            pWVar31 = extraout_ECX_28;
            if ((byte)local_7c != (byte)iVar17) goto LAB_004069da;
            if (local_40 == local_34) {
              pWVar31 = (WCHAR *)((int)local_40 * 2);
              if (pWVar31 < (WCHAR *)0x100) {
                pWVar31 = (WCHAR *)0x100;
              }
              if (local_30 == (WCHAR *)0x0) {
                pWVar16 = malloc((size_t)pWVar31);
                if (pWVar16 != (WCHAR *)0x0) goto LAB_00407d08;
              }
              else {
                pWVar16 = realloc(local_30,(size_t)pWVar31);
                if (pWVar16 == (WCHAR *)0x0) {
                  free(pWVar29);
                  pWVar29 = (WCHAR *)0x0;
                }
                else {
LAB_00407d08:
                  pWVar29 = pWVar16;
                  local_34 = pWVar31;
                }
              }
            }
            bVar8 = true;
            *(byte *)((int)pWVar29 + (int)local_40) = (byte)local_7c;
            bVar33 = true;
            pWVar31 = local_40;
            local_40 = (WCHAR *)((int)local_40 + 1);
            local_30 = pWVar29;
            goto LAB_00406a12;
          }
          pWVar31 = local_40;
          if ((((byte *)((int)local_30 + -1))[(int)local_40] == (byte)local_7c) &&
             (((uint)((int)pWVar28 - 0x2bU) & 0xfffffffd) == 0)) goto LAB_00406a58;
LAB_004069da:
          bVar10 = *pbVar3;
          if ((int)local_54 < 1) {
            if (!bVar33) {
              pWVar29 = (WCHAR *)0x7fffffff;
              goto LAB_004071d4;
            }
            if (bVar10 != 0) goto LAB_004069fd;
            goto LAB_00406a12;
          }
          if (!bVar33) {
            pWVar29 = local_54;
LAB_004071d4:
            pWVar16 = (WCHAR *)(uint)bVar10;
            pWVar31 = local_58;
            if (pWVar16 == pWVar28) {
              pbVar26 = pbVar3;
              do {
                pbVar26 = pbVar26 + 1;
                if (*pbVar26 == 0) goto LAB_00407228;
                if (pWVar29 == (WCHAR *)0x0) goto LAB_0040732f;
                pWVar28 = (WCHAR *)FUN_004056b0(pWVar16,&local_38);
                if (pWVar28 == (WCHAR *)0xffffffff) break;
                pWVar29 = (WCHAR *)((int)pWVar29 + -1);
                pWVar16 = extraout_ECX_46;
              } while (pWVar28 == (WCHAR *)(uint)*pbVar26);
              if (*pbVar26 != 0) {
LAB_0040732f:
                if (((uint)local_5c & 0x100) == 0) {
LAB_0040733e:
                  if (pWVar31 == (WCHAR *)0x0) goto LAB_00408290;
                }
                else {
                  iVar17 = (int)pbVar26 - (int)pbVar3;
                  if (iVar17 < 1) {
                    if (iVar17 != 0) goto LAB_0040733e;
LAB_00407ae2:
                    if ((WCHAR *)(uint)(byte)*pWVar31 == pWVar28) {
                      pWVar16 = pWVar31;
                      if ((int)pWVar29 < 0) goto LAB_0040733e;
                      do {
                        pWVar31 = (WCHAR *)((int)pWVar31 + 1);
                        if (((*(byte *)pWVar31 == 0) || (pWVar29 == (WCHAR *)0x0)) ||
                           (pWVar28 = (WCHAR *)FUN_004056b0(pWVar16,&local_38),
                           pWVar28 == (WCHAR *)0xffffffff)) break;
                        pWVar29 = (WCHAR *)((int)pWVar29 + -1);
                        pWVar16 = extraout_ECX_59;
                      } while (pWVar28 == (WCHAR *)(uint)*(byte *)pWVar31);
                    }
                  }
                  else {
                    do {
                      if ((byte)*pWVar31 != pbVar3[iVar12]) break;
                      pWVar31 = (WCHAR *)((int)pWVar31 + 1);
                      iVar12 = iVar12 + 1;
                    } while ((WCHAR *)((int)local_58 + iVar17) != pWVar31);
                    if (iVar17 == iVar12) goto LAB_00407ae2;
                  }
                }
                if ((byte)*pWVar31 == 0) {
                  bVar33 = false;
                  if ((int)local_54 < 1) {
                    pWVar29 = local_54;
                  }
                  local_54 = pWVar29;
                  goto LAB_00406a12;
                }
                goto LAB_00408290;
              }
            }
            else if (bVar10 != 0) {
              if (((uint)local_5c & 0x100) != 0) goto LAB_00407ae2;
              goto LAB_0040733e;
            }
LAB_00407228:
            if (*pbVar3 != 0) {
              pWVar31 = local_40;
              do {
                pWVar16 = local_30;
                if (pWVar31 == local_34) {
                  pWVar21 = (WCHAR *)((int)pWVar31 * 2);
                  if (pWVar21 < (WCHAR *)0x100) {
                    pWVar21 = (WCHAR *)0x100;
                  }
                  if (local_30 == (WCHAR *)0x0) {
                    pWVar18 = malloc((size_t)pWVar21);
                    if (pWVar18 != (WCHAR *)0x0) goto LAB_00407260;
                  }
                  else {
                    pWVar18 = realloc(local_30,(size_t)pWVar21);
                    if (pWVar18 == (WCHAR *)0x0) {
                      free(pWVar16);
                      pWVar16 = (WCHAR *)0x0;
                    }
                    else {
LAB_00407260:
                      pWVar16 = pWVar18;
                      local_34 = pWVar21;
                    }
                  }
                }
                pWVar21 = (WCHAR *)((int)pWVar31 + 1);
                *(byte *)((int)pWVar16 + (int)pWVar31) =
                     (pbVar3 + (-1 - (int)local_40))[(int)pWVar21];
                local_30 = pWVar16;
                if ((pbVar3 + (1 - (int)local_40))[(int)pWVar31] == 0) goto LAB_004072ab;
                pWVar31 = pWVar21;
              } while( true );
            }
            goto LAB_004072b3;
          }
          if (bVar10 == 0) {
            pWVar28 = (WCHAR *)FUN_004056b0(pWVar31,&local_38);
            pWVar31 = extraout_ECX_47;
            if (pWVar28 != (WCHAR *)0xffffffff) goto LAB_00406a3d;
LAB_00407451:
          }
          else {
LAB_004069fd:
            if (local_58 != (WCHAR *)0x0) {
              if ((byte)*local_58 == 0) goto LAB_00406a12;
            }
LAB_00408290:
            if (pWVar28 != (WCHAR *)0xffffffff) {
              iVar12 = local_38 + -1;
              if ((param_1[0x802] & L'\x01') == L'\0') {
                ungetc((int)pWVar28,*(FILE **)param_1);
                pWVar31 = extraout_ECX_93;
                local_38 = iVar12;
              }
              else {
                iVar17 = *(int *)(param_1 + 0x804);
                *(WCHAR **)(param_1 + iVar17 * 2 + 2) = pWVar28;
                *(int *)(param_1 + 0x804) = iVar17 + 1;
                pWVar31 = param_1;
                local_38 = iVar12;
              }
            }
          }
          if ((local_40 != (WCHAR *)0x0) &&
             ((((uint)local_5c & 0x40) == 0 || (local_40 != (WCHAR *)0x2)))) {
            pWVar31 = local_30;
            goto LAB_00407474;
          }
          local_74 = pWVar31;
          puVar27 = local_3c;
          if (local_4c == -1) goto LAB_00405e60;
          while (puVar27 != (uint *)0x0) {
            puVar4 = (uint *)puVar27[1];
            free(puVar27);
            puVar27 = puVar4;
          }
          goto LAB_004058c1;
        }
        pWVar29 = local_34;
        pWVar16 = local_30;
        if (local_34 == (WCHAR *)0x0) {
          if (local_30 == (WCHAR *)0x0) {
            pWVar16 = malloc(0x100);
            pWVar29 = extraout_ECX_85;
            if (pWVar16 == (WCHAR *)0x0) goto LAB_00408c89;
          }
          else {
            pWVar16 = realloc(local_30,0x100);
            if (pWVar16 == (WCHAR *)0x0) goto LAB_00408c81;
            pWVar29 = extraout_ECX_73;
          }
          local_34 = (WCHAR *)0x100;
        }
        *(byte *)pWVar16 = (byte)pWVar28;
        pWVar21 = (WCHAR *)0x1;
        local_30 = pWVar16;
        while (local_54 != (WCHAR *)0x0) {
          pWVar28 = (WCHAR *)FUN_004056b0(pWVar29,&local_38);
          pWVar29 = extraout_ECX_74;
          if (pWVar28 == (WCHAR *)0xffffffff) break;
          iVar12 = tolower((int)pWVar28);
          pWVar31 = local_30;
          pWVar29 = extraout_ECX_75;
          if (iVar12 != (char)(byte)pWVar21[0x20cf29]) break;
          local_54 = (WCHAR *)((int)local_54 - (uint)(0 < (int)local_54));
          pWVar29 = local_54;
          if (pWVar21 == local_34) {
            if (local_30 == (WCHAR *)0x0) {
              pWVar16 = malloc(0x100);
              pWVar29 = extraout_ECX_80;
              if (pWVar16 != (WCHAR *)0x0) goto LAB_0040851f;
            }
            else {
              pWVar16 = realloc(local_30,0x100);
              pWVar29 = extraout_ECX_76;
              if (pWVar16 == (WCHAR *)0x0) {
                free(pWVar31);
                pWVar29 = extraout_ECX_90;
                pWVar31 = (WCHAR *)0x0;
              }
              else {
LAB_0040851f:
                local_34 = (WCHAR *)0x100;
                pWVar31 = pWVar16;
              }
            }
          }
          *(byte *)((int)pWVar31 + (int)pWVar21) = (byte)pWVar28;
          local_30 = pWVar31;
          if (pWVar21 == (WCHAR *)0x2) goto code_r0x0040853b;
          pWVar21 = (WCHAR *)0x2;
        }
        local_74 = pWVar29;
        puVar27 = local_3c;
        if (local_4c == -1) goto LAB_00405e60;
        while (puVar27 != (uint *)0x0) {
          puVar4 = (uint *)puVar27[1];
          free(puVar27);
          puVar27 = puVar4;
        }
      }
      goto LAB_004058c1;
    }
    if (((uint)local_5c & 4) == 0) {
      pWVar29 = (WCHAR *)((uint)local_5c & 0x80);
      if (pWVar29 != (WCHAR *)0x0) goto LAB_00406d89;
      if (((uint)local_5c & 0x600) == 0) {
        if (local_74 == (WCHAR *)0x0) {
          local_70 = *(WCHAR **)local_64;
          local_64 = local_64 + 2;
          local_74 = pWVar31;
        }
        else {
          local_70 = param_3 + (int)local_74 * 2 + -2;
          if (local_74 == (WCHAR *)0x1) {
            local_70 = param_3;
          }
          local_70 = *(WCHAR **)local_70;
        }
        pWVar31 = local_74;
        if (local_70 == (WCHAR *)0x0) {
          puVar27 = local_3c;
          if (local_4c != -1) goto joined_r0x00407b7d;
          goto LAB_00405e60;
        }
        goto LAB_00406d89;
      }
      if (local_74 == (WCHAR *)0x0) {
        local_50 = *(WCHAR **)local_64;
        local_64 = local_64 + 2;
      }
      else {
        local_50 = param_3 + (int)local_74 * 2 + -2;
        if (local_74 == (WCHAR *)0x1) {
          local_50 = param_3;
        }
        local_50 = *(WCHAR **)local_50;
      }
      if (local_50 == (WCHAR *)0x0) {
        puVar27 = local_3c;
        if (local_4c != -1) goto joined_r0x00409487;
        goto LAB_00405e60;
      }
      local_70 = malloc(100);
      puVar27 = local_3c;
      *(WCHAR **)local_50 = local_70;
      if (local_70 == (WCHAR *)0x0) {
        local_74 = extraout_ECX_35;
        if ((((uint)local_5c & 0x400) != 0) || (local_4c == -1)) goto LAB_00405e60;
        while (puVar27 != (uint *)0x0) {
          puVar4 = (uint *)puVar27[1];
          free(puVar27);
          puVar27 = puVar4;
        }
        goto LAB_004058c9;
      }
      if (local_3c == (uint *)0x0) {
LAB_00406d57:
        local_3c = malloc(0x88);
        pWVar31 = (WCHAR *)0x1;
        uVar13 = 0;
        *local_3c = 0;
        local_3c[1] = (uint)puVar27;
      }
      else {
        uVar13 = *local_3c;
        pWVar31 = (WCHAR *)(uVar13 + 1);
        if (0x1f < uVar13) goto LAB_00406d57;
      }
      *local_3c = (uint)pWVar31;
      local_3c[uVar13 + 2] = (uint)local_50;
      local_68 = (WCHAR *)0x64;
LAB_00406d89:
      pWVar28 = (WCHAR *)FUN_004056b0(pWVar31,&local_38);
      if (pWVar28 != (WCHAR *)0xffffffff) {
        pWVar31 = local_70;
LAB_00406dc0:
        iVar12 = isspace((int)pWVar28);
        local_70 = pWVar31;
        if (iVar12 == 0) {
          pWVar21 = extraout_ECX_37;
          if (pWVar29 != (WCHAR *)0x0) goto LAB_00406dfc;
          local_70 = (WCHAR *)((int)pWVar31 + 1);
          *(byte *)pWVar31 = (byte)pWVar28;
          pWVar21 = pWVar28;
          if (((uint)local_5c & 0x600) == 0) {
LAB_00406dfa:
            goto LAB_00406dfc;
          }
          pvVar20 = *(void **)local_50;
          pWVar21 = (WCHAR *)((int)local_68 + (int)pvVar20);
          if (local_70 != pWVar21) goto LAB_00406dfa;
          pWVar21 = (WCHAR *)((int)local_68 * 2);
          while( true ) {
            pvVar20 = realloc(pvVar20,(size_t)pWVar21);
            if (pvVar20 != (void *)0x0) goto code_r0x00406ebf;
            if (pWVar21 <= (WCHAR *)((int)local_68 + 1)) break;
            pvVar20 = *(void **)local_50;
            pWVar21 = (WCHAR *)((int)local_68 + 1);
          }
          local_74 = extraout_ECX_40;
          if (((uint)local_5c & 0x400) != 0) goto LAB_00405e60;
          local_4c = local_4c + 1;
          *(byte *)(*(int *)local_50 + -1 + (int)local_68) = 0;
          puVar27 = local_3c;
          if (local_4c == -1) goto LAB_00405e60;
          while (puVar27 != (uint *)0x0) {
            puVar4 = (uint *)puVar27[1];
            free(puVar27);
            puVar27 = puVar4;
          }
          goto LAB_004058d9;
        }
        iVar12 = local_38 + -1;
        if ((param_1[0x802] & L'\x01') == L'\0') {
          ungetc((int)pWVar28,*(FILE **)param_1);
          pWVar21 = extraout_ECX_78;
          local_38 = iVar12;
        }
        else {
          iVar17 = *(int *)(param_1 + 0x804);
          *(WCHAR **)(param_1 + iVar17 * 2 + 2) = pWVar28;
          *(int *)(param_1 + 0x804) = iVar17 + 1;
          pWVar21 = param_1;
          local_38 = iVar12;
        }
        goto joined_r0x00408007;
      }
      local_74 = extraout_ECX_36;
      puVar27 = local_3c;
      if (1 < local_4c + 1U) goto joined_r0x00408c56;
      goto LAB_00405e60;
    }
switchD_00406867_caseD_53:
    pWVar30 = (WCHAR *)((uint)local_5c & 0x80);
    if (pWVar30 != (WCHAR *)0x0) {
      local_78 = local_64;
      pWVar28 = pWVar30;
      goto LAB_00406b5e;
    }
    if (((uint)local_5c & 0x600) == 0) {
      if (local_74 == (WCHAR *)0x0) {
        local_74 = local_64 + 2;
        local_60 = *(WCHAR **)local_64;
        local_78 = local_74;
      }
      else {
        local_60 = param_3 + (int)local_74 * 2 + -2;
        if (local_74 == (WCHAR *)0x1) {
          local_60 = param_3;
        }
        local_60 = *(WCHAR **)local_60;
        local_78 = local_64;
      }
      pWVar28 = local_74;
      if (local_60 == (WCHAR *)0x0) {
        puVar27 = local_3c;
        if (local_4c != -1) goto joined_r0x00406f57;
        goto LAB_00405e60;
      }
      goto LAB_00406b5e;
    }
    if (local_74 == (WCHAR *)0x0) {
      local_74 = local_64 + 2;
      local_50 = *(WCHAR **)local_64;
      local_78 = local_74;
    }
    else {
      local_50 = param_3 + (int)local_74 * 2 + -2;
      if (local_74 == (WCHAR *)0x1) {
        local_50 = param_3;
      }
      local_50 = *(WCHAR **)local_50;
      local_78 = local_64;
    }
    if (local_50 == (WCHAR *)0x0) {
      puVar27 = local_3c;
      if (local_4c != -1) goto joined_r0x00408d5d;
      goto LAB_00405e60;
    }
    local_60 = malloc(200);
    puVar27 = local_3c;
    *(WCHAR **)local_50 = local_60;
    if (local_60 == (WCHAR *)0x0) {
      local_74 = local_50;
      if ((((uint)local_5c & 0x400) != 0) || (local_4c == -1)) goto LAB_00405e60;
      while (puVar27 != (uint *)0x0) {
        puVar4 = (uint *)puVar27[1];
        free(puVar27);
        puVar27 = puVar4;
      }
      goto LAB_004058c9;
    }
    if (local_3c == (uint *)0x0) {
LAB_00406b2c:
      local_3c = malloc(0x88);
      uVar13 = 1;
      uVar23 = 0;
      *local_3c = 0;
      local_3c[1] = (uint)puVar27;
    }
    else {
      uVar23 = *local_3c;
      uVar13 = uVar23 + 1;
      if (0x1f < uVar23) goto LAB_00406b2c;
    }
    *local_3c = uVar13;
    local_3c[uVar23 + 2] = (uint)local_50;
    local_68 = (WCHAR *)0x64;
    pWVar28 = local_50;
LAB_00406b5e:
    pWVar29 = local_50;
    pWVar28 = (WCHAR *)FUN_004056b0(pWVar28,&local_38);
    if (pWVar28 != (WCHAR *)0xffffffff) {
      local_18 = 0;
      local_14 = 0;
LAB_00406ba1:
      iVar12 = isspace((int)pWVar28);
      if (iVar12 == 0) {
        local_74._0_1_ = (char)((uint)pWVar30 >> 7);
        pWVar31 = (WCHAR *)0x0;
        if ((char)local_74 != '\x01') {
          pWVar31 = local_60;
        }
        do {
          local_25[0] = (byte)pWVar28;
          iVar12 = FUN_00410a80(pWVar31,local_25,1,&local_18);
          if (iVar12 != -2) goto LAB_004070c3;
          pWVar28 = (WCHAR *)FUN_004056b0(extraout_ECX_32,&local_38);
        } while (pWVar28 != (WCHAR *)0xffffffff);
        piVar15 = _errno();
        *piVar15 = 0x2a;
        local_74 = extraout_ECX_33;
        puVar27 = local_3c;
        if (local_4c == -1) goto LAB_00405e60;
        while (puVar27 != (uint *)0x0) {
          puVar4 = (uint *)puVar27[1];
          free(puVar27);
          puVar27 = puVar4;
        }
        goto LAB_004058c1;
      }
      iVar12 = local_38 + -1;
      if ((param_1[0x802] & L'\x01') == L'\0') {
        ungetc((int)pWVar28,*(FILE **)param_1);
        pWVar31 = extraout_ECX_92;
        local_38 = iVar12;
      }
      else {
        iVar17 = *(int *)(param_1 + 0x804);
        *(WCHAR **)(param_1 + iVar17 * 2 + 2) = pWVar28;
        *(int *)(param_1 + 0x804) = iVar17 + 1;
        pWVar31 = param_1;
        local_38 = iVar12;
      }
      goto LAB_0040712a;
    }
    local_74 = extraout_ECX_31;
    puVar27 = local_3c;
    if (1 < local_4c + 1U) goto joined_r0x004087eb;
    goto LAB_00405e60;
  }
LAB_00405ed8:
  if (((uint)local_5c & 4) == 0) {
    pWVar29 = (WCHAR *)0x1;
    if (pWVar30 != (WCHAR *)0xffffffff) {
      pWVar29 = pWVar30;
    }
    if (((uint)local_5c & 0x80) != 0) {
      pWVar28 = (WCHAR *)FUN_004056b0(pWVar30,&local_38);
      local_74 = extraout_ECX_19;
      if (pWVar28 != (WCHAR *)0xffffffff) {
        pWVar31 = extraout_ECX_19;
        do {
          pWVar29 = (WCHAR *)((int)pWVar29 + -1);
          if ((int)pWVar29 < 1) break;
          pWVar28 = (WCHAR *)FUN_004056b0(pWVar31,&local_38);
          pWVar31 = extraout_ECX_20;
        } while (pWVar28 != (WCHAR *)0xffffffff);
        local_40 = (WCHAR *)0x0;
        goto LAB_00405902;
      }
LAB_00407deb:
      puVar27 = local_3c;
      if (1 < local_4c + 1U) goto joined_r0x00407e01;
      goto LAB_00405e60;
    }
    if (((uint)local_5c & 0x600) == 0) {
      if (local_74 == (WCHAR *)0x0) {
        local_70 = *(WCHAR **)local_64;
        local_64 = local_64 + 2;
      }
      else {
        local_70 = param_3 + (int)local_74 * 2 + -2;
        if (local_74 == (WCHAR *)0x1) {
          local_70 = param_3;
        }
        local_70 = *(WCHAR **)local_70;
      }
      if (local_70 == (WCHAR *)0x0) {
        local_74 = (WCHAR *)0x0;
        puVar27 = local_3c;
        if (local_4c != -1) goto joined_r0x00409548;
        goto LAB_00405e60;
      }
      pWVar28 = (WCHAR *)FUN_004056b0(local_70,&local_38);
      pWVar31 = extraout_ECX_63;
      local_74 = extraout_ECX_63;
      if (pWVar28 == (WCHAR *)0xffffffff) goto LAB_00407deb;
    }
    else {
      if (local_74 == (WCHAR *)0x0) {
        local_74 = *(WCHAR **)local_64;
        local_64 = local_64 + 2;
        local_50 = local_74;
      }
      else {
        local_50 = param_3 + (int)local_74 * 2 + -2;
        if (local_74 == (WCHAR *)0x1) {
          local_50 = param_3;
        }
        local_50 = *(WCHAR **)local_50;
      }
      if (local_50 == (WCHAR *)0x0) {
        puVar27 = local_3c;
        if (local_4c != -1) goto joined_r0x0040929b;
        goto LAB_00405e60;
      }
      local_68 = (WCHAR *)0x400;
      if ((int)pWVar29 < 0x401) {
        local_68 = pWVar29;
      }
      local_70 = malloc((size_t)local_68);
      puVar27 = local_3c;
      *(WCHAR **)local_50 = local_70;
      if (local_70 == (WCHAR *)0x0) {
        local_74 = local_50;
        if ((((uint)local_5c & 0x400) != 0) || (local_4c == -1)) goto LAB_00405e60;
        while (puVar27 != (uint *)0x0) {
          puVar4 = (uint *)puVar27[1];
          free(puVar27);
          puVar27 = puVar4;
        }
        goto LAB_004058c9;
      }
      if (local_3c == (uint *)0x0) {
LAB_00405f80:
        local_3c = malloc(0x88);
        uVar13 = 1;
        uVar23 = 0;
        *local_3c = 0;
        local_3c[1] = (uint)puVar27;
      }
      else {
        uVar23 = *local_3c;
        uVar13 = uVar23 + 1;
        if (0x1f < uVar23) goto LAB_00405f80;
      }
      *local_3c = uVar13;
      local_3c[uVar23 + 2] = (uint)local_50;
      pWVar28 = (WCHAR *)FUN_004056b0(local_50,&local_38);
      pWVar31 = extraout_ECX_11;
      if (pWVar28 == (WCHAR *)0xffffffff) {
        local_74 = extraout_ECX_11;
        if (local_4c + 1U < 2) goto LAB_00405e60;
        puVar27 = local_3c;
        do {
          puVar4 = (uint *)puVar27[1];
          free(puVar27);
          puVar27 = puVar4;
joined_r0x00407e01:
        } while (puVar27 != (uint *)0x0);
        goto LAB_004058c1;
      }
    }
    do {
      if (((uint)local_5c & 0x600) == 0) {
LAB_00405ffd:
      }
      else {
        pvVar20 = *(void **)local_50;
        pWVar31 = local_68;
        if (local_70 != (WCHAR *)((int)pvVar20 + (int)local_68)) goto LAB_00405ffd;
        pWVar31 = (WCHAR *)((int)pWVar29 + -1);
        if ((int)local_68 < (int)pWVar29) {
          pWVar31 = local_68;
        }
        pWVar30 = (WCHAR *)((int)local_68 + (int)pWVar31);
        while (pvVar20 = realloc(pvVar20,(size_t)pWVar30), pvVar20 == (void *)0x0) {
          local_74 = (WCHAR *)((int)local_68 + 1);
          if (pWVar30 <= local_74) goto LAB_00405e60;
          pvVar20 = *(void **)local_50;
          pWVar30 = local_74;
        }
        *(void **)local_50 = pvVar20;
        local_70 = (WCHAR *)((int)pvVar20 + (int)local_68);
        pWVar31 = local_50;
        local_68 = pWVar30;
      }
      pWVar29 = (WCHAR *)((int)pWVar29 + -1);
      *(byte *)local_70 = (byte)pWVar28;
      local_70 = (WCHAR *)((int)local_70 + 1);
      if ((int)pWVar29 < 1) break;
      pWVar28 = (WCHAR *)FUN_004056b0(pWVar31,&local_38);
      pWVar31 = extraout_ECX_12;
    } while (pWVar28 != (WCHAR *)0xffffffff);
    if (((local_50 != (WCHAR *)0x0) && (pvVar20 = *(void **)local_50, pvVar20 != (void *)0x0)) &&
       (local_68 != (WCHAR *)((int)local_70 - (int)pvVar20))) {
      pvVar20 = realloc(pvVar20,(size_t)((int)local_70 - (int)pvVar20));
      pWVar31 = extraout_ECX_13;
      if (pvVar20 != (void *)0x0) {
        *(void **)local_50 = pvVar20;
      }
    }
    local_4c = local_4c + 1;
    local_40 = (WCHAR *)0x0;
    local_50 = (WCHAR *)0x0;
    goto LAB_00405902;
  }
switchD_00406867_caseD_43:
  local_54 = (WCHAR *)0x1;
  if (pWVar30 != (WCHAR *)0xffffffff) {
    local_54 = pWVar30;
  }
  pWVar30 = (WCHAR *)((uint)local_5c & 0x80);
  if (pWVar30 == (WCHAR *)0x0) {
    if (((uint)local_5c & 0x600) == 0) {
      if (local_74 == (WCHAR *)0x0) {
        local_74 = local_64 + 2;
        local_60 = *(WCHAR **)local_64;
        local_78 = local_74;
      }
      else {
        local_60 = param_3 + (int)local_74 * 2 + -2;
        if (local_74 == (WCHAR *)0x1) {
          local_60 = param_3;
        }
        local_60 = *(WCHAR **)local_60;
        local_78 = local_64;
      }
      if (local_60 == (WCHAR *)0x0) {
        puVar27 = local_3c;
        if (local_4c != -1) goto joined_r0x004090fd;
        goto LAB_00405e60;
      }
    }
    else {
      if (local_74 == (WCHAR *)0x0) {
        local_74 = local_64 + 2;
        local_50 = *(WCHAR **)local_64;
        local_78 = local_74;
      }
      else {
        local_50 = param_3 + (int)local_74 * 2 + -2;
        if (local_74 == (WCHAR *)0x1) {
          local_50 = param_3;
        }
        local_50 = *(WCHAR **)local_50;
        local_78 = local_64;
      }
      if (local_50 == (WCHAR *)0x0) {
        puVar27 = local_3c;
        if (local_4c != -1) goto joined_r0x00408ff1;
        goto LAB_00405e60;
      }
      local_68 = (WCHAR *)0x400;
      if ((int)local_54 < 0x401) {
        local_68 = local_54;
      }
      local_60 = malloc((int)local_68 * 2);
      puVar27 = local_3c;
      *(WCHAR **)local_50 = local_60;
      if (local_60 == (WCHAR *)0x0) {
        local_74 = local_50;
        if ((((uint)local_5c & 0x400) != 0) || (local_4c == -1)) goto LAB_00405e60;
        while (puVar27 != (uint *)0x0) {
          puVar4 = (uint *)puVar27[1];
          free(puVar27);
          puVar27 = puVar4;
        }
        goto LAB_004058c9;
      }
      if (local_3c == (uint *)0x0) {
LAB_00406161:
        local_3c = malloc(0x88);
        uVar13 = 1;
        uVar23 = 0;
        *local_3c = 0;
        local_3c[1] = (uint)puVar27;
      }
      else {
        uVar23 = *local_3c;
        uVar13 = uVar23 + 1;
        if (0x1f < uVar23) goto LAB_00406161;
      }
      *local_3c = uVar13;
      local_3c[uVar23 + 2] = (uint)local_50;
      local_74 = local_50;
    }
  }
  else {
    local_78 = local_64;
    local_74 = pWVar30;
  }
  pWVar28 = (WCHAR *)FUN_004056b0(local_74,&local_38);
  if (pWVar28 != (WCHAR *)0xffffffff) {
    local_18 = 0;
    local_14 = 0;
LAB_00405dcb:
    local_25[0] = (byte)pWVar28;
    if ((pWVar30 == (WCHAR *)0x0) && (((uint)local_5c & 0x600) != 0)) {
      pvVar20 = *(void **)local_50;
      if (local_60 == (WCHAR *)((int)pvVar20 + (int)local_68 * 2)) {
        pWVar31 = (WCHAR *)((int)local_54 + -1);
        if ((int)local_68 <= (int)local_54) {
          pWVar31 = local_68;
        }
        pWVar31 = (WCHAR *)((int)pWVar31 + (int)local_68);
        while (pvVar20 = realloc(pvVar20,(int)pWVar31 * 2), pvVar20 == (void *)0x0) {
          local_74 = (WCHAR *)((int)local_68 + 1);
          if (pWVar31 <= local_74) goto LAB_00405e60;
          pvVar20 = *(void **)local_50;
          pWVar31 = local_74;
        }
        *(void **)local_50 = pvVar20;
        local_60 = (WCHAR *)((int)pvVar20 + (int)local_68 * 2);
        local_68 = pWVar31;
      }
    }
    local_74._0_1_ = (char)((uint)pWVar30 >> 7);
    pWVar31 = (WCHAR *)0x0;
    if ((char)local_74 != '\x01') {
      pWVar31 = local_60;
    }
    while( true ) {
      iVar12 = FUN_00410a80(pWVar31,local_25,1,&local_18);
      if (iVar12 != -2) goto LAB_00407063;
      pWVar28 = (WCHAR *)FUN_004056b0(extraout_ECX_10,&local_38);
      if (pWVar28 == (WCHAR *)0xffffffff) break;
      local_25[0] = (byte)pWVar28;
    }
    piVar15 = _errno();
    *piVar15 = 0x2a;
    local_74 = extraout_ECX_21;
    puVar27 = local_3c;
    if (local_4c == -1) goto LAB_00405e60;
    while (puVar27 != (uint *)0x0) {
      puVar4 = (uint *)puVar27[1];
      free(puVar27);
      puVar27 = puVar4;
    }
    goto LAB_004058c1;
  }
  local_74 = extraout_ECX_09;
  puVar27 = local_3c;
  if (local_4c + 1U < 2) goto LAB_00405e60;
  while (puVar27 != (uint *)0x0) {
    puVar4 = (uint *)puVar27[1];
    free(puVar27);
    puVar27 = puVar4;
  }
  goto LAB_004058c1;
joined_r0x00409548:
  while (puVar27 != (uint *)0x0) {
    puVar4 = (uint *)puVar27[1];
    free(puVar27);
    puVar27 = puVar4;
  }
  goto LAB_004058c1;
joined_r0x0040929b:
  while (puVar27 != (uint *)0x0) {
    puVar4 = (uint *)puVar27[1];
    free(puVar27);
    puVar27 = puVar4;
  }
  goto LAB_004058d9;
joined_r0x004090fd:
  while (puVar27 != (uint *)0x0) {
    puVar4 = (uint *)puVar27[1];
    free(puVar27);
    puVar27 = puVar4;
  }
  goto LAB_004058c1;
joined_r0x00408ff1:
  while (puVar27 != (uint *)0x0) {
    puVar4 = (uint *)puVar27[1];
    free(puVar27);
    puVar27 = puVar4;
  }
  goto LAB_004058d9;
LAB_00407063:
  if (iVar12 == 1) {
    local_54 = (WCHAR *)((int)local_54 + -1);
    local_60 = local_60 + 1;
    pWVar31 = extraout_ECX_10;
    if ((int)local_54 < 1) goto LAB_00407097;
    pWVar28 = (WCHAR *)FUN_004056b0(extraout_ECX_10,&local_38);
    pWVar31 = extraout_ECX_43;
    if (pWVar28 == (WCHAR *)0xffffffff) goto LAB_00407097;
    goto LAB_00405dcb;
  }
  piVar15 = _errno();
  *piVar15 = 0x2a;
  local_74 = extraout_ECX_87;
  puVar27 = local_3c;
  if (local_4c == -1) goto LAB_00405e60;
  while (puVar27 != (uint *)0x0) {
    puVar4 = (uint *)puVar27[1];
    free(puVar27);
    puVar27 = puVar4;
  }
  goto LAB_004058c1;
LAB_00407097:
  if (pWVar30 == (WCHAR *)0x0) {
    if ((local_50 != (WCHAR *)0x0) && (pvVar20 = *(void **)local_50, pvVar20 != (void *)0x0)) {
      pWVar31 = (WCHAR *)((int)local_68 * 2);
      if (pWVar31 != (WCHAR *)((int)local_60 - (int)pvVar20)) {
        pvVar20 = realloc(pvVar20,(size_t)((int)local_60 - (int)pvVar20));
        pWVar31 = extraout_ECX_98;
        if (pvVar20 != (void *)0x0) {
          *(void **)local_50 = pvVar20;
        }
      }
    }
    local_4c = local_4c + 1;
    local_50 = (WCHAR *)0x0;
    local_64 = local_78;
    local_40 = (WCHAR *)0x0;
    goto LAB_00405902;
  }
  goto LAB_004070a7;
joined_r0x00408e38:
  while (puVar27 != (uint *)0x0) {
    puVar4 = (uint *)puVar27[1];
    free(puVar27);
    puVar27 = puVar4;
  }
  goto LAB_004058c1;
joined_r0x00406cb0:
  while (puVar27 != (uint *)0x0) {
    puVar4 = (uint *)puVar27[1];
    free(puVar27);
    puVar27 = puVar4;
  }
  goto LAB_004058c1;
LAB_00406300:
  *(byte *)((int)pWVar30 + uVar13) = 1;
  bVar1 = *param_2;
  goto joined_r0x004062f0;
joined_r0x00408be9:
  while (puVar27 != (uint *)0x0) {
    puVar4 = (uint *)puVar27[1];
    free(puVar27);
    puVar27 = puVar4;
  }
  goto LAB_004058c1;
LAB_004072ab:
  local_40 = pWVar21;
LAB_004072b3:
  pWVar31 = local_40;
  if ((int)local_54 < 1) {
    bVar33 = true;
  }
  else {
    bVar33 = true;
    local_54 = pWVar29;
  }
LAB_00406a12:
  while( true ) {
    if (local_54 == (WCHAR *)0x0) goto LAB_00407451;
    pWVar28 = (WCHAR *)FUN_004056b0(pWVar31,&local_38);
    pWVar31 = extraout_ECX_29;
    if (pWVar28 == (WCHAR *)0xffffffff) goto LAB_00407451;
    if ((int)local_54 < 1) goto LAB_00406990;
LAB_00406a3d:
    local_54 = (WCHAR *)((int)local_54 + -1);
    iVar12 = isdigit((int)pWVar28);
    pWVar31 = extraout_ECX_30;
    if (iVar12 == 0) break;
LAB_00406a58:
    pWVar29 = local_30;
    if (local_40 == local_34) {
      pWVar31 = (WCHAR *)((int)local_40 * 2);
      if (pWVar31 < (WCHAR *)0x100) {
        pWVar31 = (WCHAR *)0x100;
      }
      if (local_30 == (WCHAR *)0x0) {
        pWVar16 = malloc((size_t)pWVar31);
        if (pWVar16 != (WCHAR *)0x0) goto LAB_00406a93;
      }
      else {
        pWVar16 = realloc(local_30,(size_t)pWVar31);
        if (pWVar16 == (WCHAR *)0x0) {
          free(pWVar29);
          pWVar29 = (WCHAR *)0x0;
        }
        else {
LAB_00406a93:
          pWVar29 = pWVar16;
          local_34 = pWVar31;
        }
      }
    }
    *(byte *)((int)pWVar29 + (int)local_40) = (byte)pWVar28;
    pWVar31 = local_40;
    local_40 = (WCHAR *)((int)local_40 + 1);
    local_30 = pWVar29;
  }
  goto LAB_004069a2;
code_r0x0040853b:
  local_40 = (WCHAR *)0x3;
  if (local_54 != (WCHAR *)0x0) {
    pWVar28 = (WCHAR *)FUN_004056b0(pWVar31,&local_38);
    if (pWVar28 != (WCHAR *)0xffffffff) {
      iVar12 = tolower((int)pWVar28);
      if (iVar12 == 0x69) {
        pWVar29 = (WCHAR *)((int)local_54 + -1);
        if ((int)local_54 < 1) {
          pWVar29 = local_54;
        }
        local_30 = FUN_00405610(pWVar31,(size_t *)&local_34);
        *(byte *)((int)local_30 + 3) = (byte)pWVar28;
        local_78 = (WCHAR *)0x0;
        pWVar16 = (WCHAR *)0x4;
        local_54 = pWVar29;
        do {
          if ((local_54 == (WCHAR *)0x0) ||
             (pWVar28 = (WCHAR *)FUN_004056b0(pWVar28,&local_38), pWVar28 == (WCHAR *)0xffffffff))
          goto LAB_004081d7;
          iVar12 = tolower((int)pWVar28);
          pWVar29 = local_30;
          if (iVar12 != "inity"[(int)local_78 + 1]) goto LAB_004081d7;
          pWVar21 = (WCHAR *)((int)local_54 + -1);
          if ((int)local_54 < 1) {
            pWVar21 = local_54;
          }
          pWVar31 = local_30;
          if (pWVar16 == local_34) {
            pWVar18 = (WCHAR *)0x100;
            if ((WCHAR *)0xff < (WCHAR *)((int)pWVar16 * 2)) {
              pWVar18 = (WCHAR *)((int)pWVar16 * 2);
            }
            if (local_30 == (WCHAR *)0x0) {
              pWVar31 = malloc((size_t)pWVar18);
              local_30 = extraout_ECX_97;
              pWVar29 = extraout_ECX_97;
              if (pWVar31 != (WCHAR *)0x0) goto LAB_004093c1;
            }
            else {
              pWVar31 = realloc(local_30,(size_t)pWVar18);
              if (pWVar31 == (WCHAR *)0x0) {
                free(pWVar29);
                local_30 = extraout_ECX_96;
              }
              else {
LAB_004093c1:
                local_30 = pWVar29;
                local_34 = pWVar18;
              }
            }
          }
          local_40 = (WCHAR *)((int)pWVar16 + 1);
          local_78 = (WCHAR *)((int)local_78 + 1);
          *(byte *)((int)pWVar31 + (int)pWVar16) = (byte)pWVar28;
          if (local_78 == (WCHAR *)0x4) goto LAB_00409409;
          pWVar28 = local_30;
          pWVar16 = local_40;
          local_54 = pWVar21;
          local_30 = pWVar31;
        } while( true );
      }
      iVar12 = local_38 + -1;
      if ((param_1[0x802] & L'\x01') == L'\0') {
        ungetc((int)pWVar28,*(FILE **)param_1);
      }
      else {
        iVar17 = *(int *)(param_1 + 0x804);
        *(WCHAR **)(param_1 + iVar17 * 2 + 2) = pWVar28;
        *(int *)(param_1 + 0x804) = iVar17 + 1;
      }
      local_40 = (WCHAR *)0x3;
      local_38 = iVar12;
    }
  }
LAB_00407474:
  if (local_40 == local_34) {
    pWVar29 = (WCHAR *)((int)local_40 * 2);
    if (pWVar29 < (WCHAR *)0x100) {
      pWVar29 = (WCHAR *)0x100;
    }
    if (pWVar31 == (WCHAR *)0x0) {
      pWVar16 = malloc((size_t)pWVar29);
      if (pWVar16 != (WCHAR *)0x0) goto LAB_004074af;
    }
    else {
      pWVar16 = realloc(pWVar31,(size_t)pWVar29);
      if (pWVar16 == (WCHAR *)0x0) {
        free(pWVar31);
        pWVar31 = (WCHAR *)0x0;
      }
      else {
LAB_004074af:
        pWVar31 = pWVar16;
        local_34 = pWVar29;
      }
    }
  }
  *(byte *)((int)pWVar31 + (int)local_40) = 0;
  uVar13 = (uint)local_5c & 0x80;
  local_30 = pWVar31;
  if (((uint)local_5c & 8) == 0) {
    if (((uint)local_5c & 4) == 0) {
      fVar34 = FUN_0040c5c0((byte *)pWVar31,(int *)&local_2c);
      if (uVar13 != 0) goto LAB_00407e40;
      if (pWVar31 == local_2c) goto LAB_00407e56;
      fVar35 = -fVar34;
      if (pWVar30 != (WCHAR *)0x2d) {
        fVar35 = fVar34;
      }
      if (local_74 == (WCHAR *)0x0) {
        **(float **)local_64 = (float)fVar35;
        pWVar31 = local_64;
        local_64 = local_64 + 2;
      }
      else {
        pWVar31 = (WCHAR *)((int)local_74 + -1);
        pWVar30 = param_3 + (int)local_74 * 2 + -2;
        if (pWVar31 == (WCHAR *)0x0) {
          pWVar30 = param_3;
        }
        **(float **)pWVar30 = (float)fVar35;
      }
    }
    else {
      fVar34 = FUN_0040c660((byte *)pWVar31,(int *)&local_2c);
      if (uVar13 != 0) {
LAB_00407e40:
        local_40 = (WCHAR *)0x0;
        if (pWVar31 == local_2c) {
LAB_00407e56:
          local_74 = pWVar31;
          puVar27 = local_3c;
          if (local_4c != -1) {
            while (puVar27 != (uint *)0x0) {
              puVar4 = (uint *)puVar27[1];
              free(puVar27);
              puVar27 = puVar4;
            }
            if (local_50 != (WCHAR *)0x0) {
              free(*(void **)local_50);
              local_50[0] = L'\0';
              local_50[1] = L'\0';
            }
            free(pWVar31);
            return local_4c;
          }
          goto LAB_00405e60;
        }
        goto LAB_00405902;
      }
      if (pWVar31 == local_2c) goto LAB_00407e56;
      dVar7 = -(double)fVar34;
      if (pWVar30 != (WCHAR *)0x2d) {
        dVar7 = (double)fVar34;
      }
      if (local_74 == (WCHAR *)0x0) {
        **(double **)local_64 = dVar7;
        pWVar31 = local_64;
        local_64 = local_64 + 2;
      }
      else {
        pWVar31 = (WCHAR *)((int)local_74 + -1);
        pWVar30 = param_3 + (int)local_74 * 2 + -2;
        if (pWVar31 == (WCHAR *)0x0) {
          pWVar30 = param_3;
        }
        **(double **)pWVar30 = dVar7;
      }
    }
  }
  else {
    fVar34 = FUN_0040c660((byte *)pWVar31,(int *)&local_2c);
    if (uVar13 != 0) {
      if (pWVar31 == local_2c) goto LAB_00407e56;
LAB_004067df:
      local_40 = (WCHAR *)0x0;
      goto LAB_00405902;
    }
    if (pWVar31 == local_2c) goto LAB_00407e56;
    if (pWVar30 == (WCHAR *)0x2d) {
      fVar34 = -fVar34;
    }
    if (local_74 == (WCHAR *)0x0) {
      **(float10 **)local_64 = fVar34;
      pWVar31 = local_64;
      local_64 = local_64 + 2;
    }
    else {
      pWVar30 = param_3 + (int)local_74 * 2 + -2;
      if (local_74 == (WCHAR *)0x1) {
        pWVar30 = param_3;
      }
      **(float10 **)pWVar30 = fVar34;
      if (pWVar31 == local_2c) goto LAB_00407e56;
    }
  }
LAB_00406643:
  local_4c = local_4c + 1;
  local_40 = (WCHAR *)0x0;
LAB_00405902:
  bVar10 = *param_2;
  if (bVar10 == 0) goto code_r0x0040590d;
  goto LAB_00405815;
LAB_00409409:
  local_30 = pWVar31;
  goto LAB_00407474;
code_r0x00408450:
  local_40 = (WCHAR *)0x3;
  goto LAB_00407474;
joined_r0x004090b7:
  while (puVar27 != (uint *)0x0) {
    puVar4 = (uint *)puVar27[1];
    free(puVar27);
    puVar27 = puVar4;
  }
  goto LAB_004058c1;
joined_r0x00407b7d:
  while (puVar27 != (uint *)0x0) {
    puVar4 = (uint *)puVar27[1];
    free(puVar27);
    puVar27 = puVar4;
  }
  goto LAB_004058c1;
joined_r0x00409487:
  while (puVar27 != (uint *)0x0) {
    puVar4 = (uint *)puVar27[1];
    free(puVar27);
    puVar27 = puVar4;
  }
  goto LAB_004058d9;
code_r0x00406ebf:
  *(void **)local_50 = pvVar20;
  local_70 = (WCHAR *)((int)local_68 + (int)pvVar20);
  local_68 = pWVar21;
LAB_00406dfc:
  if (0 < (int)pWVar30) {
    pWVar30 = (WCHAR *)((int)pWVar30 + -1);
    if (pWVar30 == (WCHAR *)0x0) goto joined_r0x00408007;
  }
  pWVar28 = (WCHAR *)FUN_004056b0(pWVar21,&local_38);
  pWVar31 = local_70;
  pWVar21 = extraout_ECX_38;
  if (pWVar28 == (WCHAR *)0xffffffff) goto joined_r0x00408007;
  goto LAB_00406dc0;
joined_r0x00408c56:
  while (puVar27 != (uint *)0x0) {
    puVar4 = (uint *)puVar27[1];
    free(puVar27);
    puVar27 = puVar4;
  }
  goto LAB_004058c1;
joined_r0x00406f57:
  while (puVar27 != (uint *)0x0) {
    puVar4 = (uint *)puVar27[1];
    free(puVar27);
    puVar27 = puVar4;
  }
  goto LAB_004058c1;
joined_r0x00408d5d:
  while (puVar27 != (uint *)0x0) {
    puVar4 = (uint *)puVar27[1];
    free(puVar27);
    puVar27 = puVar4;
  }
  goto LAB_004058d9;
joined_r0x004087eb:
  while (puVar27 != (uint *)0x0) {
    puVar4 = (uint *)puVar27[1];
    free(puVar27);
    puVar27 = puVar4;
  }
  goto LAB_004058c1;
LAB_00407125:
LAB_0040712a:
  if (pWVar30 == (WCHAR *)0x0) {
    *local_60 = L'\0';
    local_60 = local_60 + 1;
    if (local_50 != (WCHAR *)0x0) {
      pvVar20 = *(void **)local_50;
      if (pvVar20 != (void *)0x0) {
        pWVar31 = (WCHAR *)((int)local_68 * 2);
        if ((WCHAR *)((int)local_68 * 2) != (WCHAR *)((int)local_60 - (int)pvVar20)) {
          pvVar20 = realloc(pvVar20,(size_t)((int)local_60 - (int)pvVar20));
          pWVar31 = extraout_ECX_45;
          if (pvVar20 != (void *)0x0) {
            *(void **)local_50 = pvVar20;
            pWVar31 = local_50;
          }
        }
      }
    }
    local_4c = local_4c + 1;
    local_64 = local_78;
    local_50 = (WCHAR *)0x0;
    local_40 = (WCHAR *)0x0;
    goto LAB_00405902;
  }
LAB_004070a7:
  local_64 = local_78;
  goto LAB_004067df;
joined_r0x00406890:
  while (puVar27 != (uint *)0x0) {
    puVar4 = (uint *)puVar27[1];
    free(puVar27);
    puVar27 = puVar4;
  }
  goto LAB_004058c1;
joined_r0x00408f17:
  while (puVar27 != (uint *)0x0) {
    puVar4 = (uint *)puVar27[1];
    free(puVar27);
    puVar27 = puVar4;
  }
  goto LAB_004058c1;
code_r0x0040785f:
  local_54 = (WCHAR *)((int)local_54 - (uint)(0 < (int)local_54));
  if (local_54 == (WCHAR *)0x0) goto LAB_00407887;
  goto LAB_00407867;
LAB_00407887:
  pWVar30 = local_7c;
  if (local_7c == (WCHAR *)0x0) {
LAB_00407893:
    if (((uint)local_5c & 0x20) == 0) goto LAB_004078aa;
    iVar12 = tolower((int)pWVar28);
    pWVar30 = extraout_ECX_54;
    if ((char)iVar12 != '(') goto LAB_004078aa;
    pbVar26 = &DAT_00419e49;
    do {
      pWVar28 = (WCHAR *)FUN_004056b0(pWVar30,&local_38);
      pWVar30 = extraout_ECX_65;
      if (pWVar28 == (WCHAR *)0xffffffff) goto LAB_004078da;
      bVar10 = *pbVar26;
      pWVar30 = (WCHAR *)(uint)bVar10;
      iVar12 = tolower((int)pWVar28);
      pWVar29 = local_30;
      if (bVar10 != (byte)iVar12) goto LAB_004078b1;
      pbVar26 = pbVar26 + 1;
    } while (pbVar26 != &DAT_00419e4d);
    if (local_34 == (WCHAR *)0x0) {
      if (local_30 == (WCHAR *)0x0) {
        pWVar31 = malloc(0x100);
        if (pWVar31 == (WCHAR *)0x0) goto LAB_00408c89;
      }
      else {
        pWVar31 = realloc(local_30,0x100);
        if (pWVar31 == (WCHAR *)0x0) {
          free(pWVar29);
LAB_00408c89:
          DAT_00000000 = 0;
                    /* WARNING: Does not return */
          pcVar6 = (code *)invalidInstructionException();
          (*pcVar6)();
        }
      }
      local_34 = (WCHAR *)0x100;
      local_7c = (WCHAR *)0x1;
      *(byte *)pWVar31 = 0x30;
    }
    else {
      *(byte *)local_30 = 0x30;
      if (local_34 == (WCHAR *)0x1) {
        local_48 = (WCHAR *)0x100;
        local_7c = (WCHAR *)0x1;
        goto LAB_00408164;
      }
      local_7c = (WCHAR *)0x1;
      pWVar31 = local_30;
    }
  }
  else {
LAB_0040653b:
    if (local_7c == (WCHAR *)0x1) {
LAB_00406540:
      if (((byte)*local_30 - 0x2b & 0xfd) == 0) {
LAB_004078aa:
        if (pWVar28 != (WCHAR *)0xffffffff) {
LAB_004078b1:
          if ((param_1[0x802] & L'\x01') == L'\0') {
            ungetc((int)pWVar28,*(FILE **)param_1);
            pWVar30 = extraout_ECX_99;
          }
          else {
            iVar12 = *(int *)(param_1 + 0x804);
            *(WCHAR **)(param_1 + iVar12 * 2 + 2) = pWVar28;
            *(int *)(param_1 + 0x804) = iVar12 + 1;
          }
        }
LAB_004078da:
        local_74 = pWVar30;
        puVar27 = local_3c;
        if (local_4c != -1) goto joined_r0x004078eb;
        goto LAB_00405e60;
      }
      local_7c = (WCHAR *)0x1;
    }
    if (pWVar28 != (WCHAR *)0xffffffff) {
LAB_0040655c:
      iVar12 = local_38 + -1;
      if ((param_1[0x802] & L'\x01') == L'\0') {
        ungetc((int)pWVar28,*(FILE **)param_1);
        local_38 = iVar12;
      }
      else {
        iVar17 = *(int *)(param_1 + 0x804);
        *(WCHAR **)(param_1 + iVar17 * 2 + 2) = pWVar28;
        *(int *)(param_1 + 0x804) = iVar17 + 1;
        local_38 = iVar12;
      }
    }
    pWVar31 = local_30;
    if (local_7c == local_34) {
      local_48 = (WCHAR *)0x100;
      if ((WCHAR *)0xff < (WCHAR *)((int)local_7c * 2)) {
        local_48 = (WCHAR *)((int)local_7c * 2);
      }
      if (local_30 == (WCHAR *)0x0) {
        pWVar31 = malloc((size_t)local_48);
        if (pWVar31 != (WCHAR *)0x0) goto LAB_004065c1;
      }
      else {
LAB_00408164:
        pWVar30 = local_30;
        pWVar31 = realloc(local_30,(size_t)local_48);
        if (pWVar31 == (WCHAR *)0x0) {
          free(pWVar30);
        }
        else {
LAB_004065c1:
          local_34 = local_48;
        }
      }
    }
  }
  *(byte *)((int)pWVar31 + (int)local_7c) = 0;
  local_40 = (WCHAR *)((uint)local_5c & 0x10);
  local_30 = pWVar31;
  if (((uint)local_5c & 8) == 0) {
    if (local_40 == (WCHAR *)0x0) {
      uVar19 = strtoul((char *)pWVar31,(char **)&local_2c,(int)local_78);
      if (pWVar31 == local_2c) goto LAB_00408dd9;
      if (((uint)local_5c & 0x80) != 0) goto LAB_00405902;
      if (((uint)local_5c & 4) != 0) goto LAB_00408743;
      if (((uint)local_5c & 2) != 0) goto LAB_00408ab2;
      if (((uint)local_5c & 1) != 0) {
        if (local_74 != (WCHAR *)0x0) {
          bVar33 = false;
          pWVar31 = local_74;
          while (pWVar31 = (WCHAR *)((int)pWVar31 + -1), pWVar31 != (WCHAR *)0x0) {
            bVar33 = true;
          }
          goto LAB_00407f5d;
        }
LAB_00407603:
        **(undefined1 **)local_64 = (char)uVar19;
        pWVar31 = local_64 + 2;
        local_64 = local_64 + 2;
        goto LAB_00406643;
      }
      if (local_74 != (WCHAR *)0x0) {
        bVar33 = false;
        pWVar31 = local_74;
        while (pWVar31 = (WCHAR *)((int)pWVar31 + -1), pWVar31 != (WCHAR *)0x0) {
          bVar33 = true;
        }
        goto LAB_00409045;
      }
LAB_0040874f:
      pWVar31 = local_64 + 2;
      **(ulong **)local_64 = uVar19;
      local_64 = pWVar31;
    }
    else {
      uVar19 = strtol((char *)pWVar31,(char **)&local_2c,(int)local_78);
      if (pWVar31 == local_2c) goto LAB_00408dd9;
      if (((uint)local_5c & 0x80) != 0) goto LAB_004067df;
      if (((uint)local_5c & 4) == 0) {
        if (((uint)local_5c & 2) == 0) {
          if (((uint)local_5c & 1) == 0) {
            if (local_74 == (WCHAR *)0x0) goto LAB_0040874f;
            bVar33 = false;
            pWVar31 = local_74;
            while (pWVar31 = (WCHAR *)((int)pWVar31 + -1), pWVar31 != (WCHAR *)0x0) {
              bVar33 = true;
            }
LAB_00409045:
            pWVar31 = param_3 + (int)local_74 * 2 + -2;
            if (!bVar33) {
              pWVar31 = param_3;
            }
            **(ulong **)pWVar31 = uVar19;
            pWVar31 = param_3;
          }
          else {
            if (local_74 == (WCHAR *)0x0) goto LAB_00407603;
            bVar33 = false;
            pWVar31 = local_74;
            while (pWVar31 = (WCHAR *)((int)pWVar31 + -1), pWVar31 != (WCHAR *)0x0) {
              bVar33 = true;
            }
LAB_00407f5d:
            pWVar31 = param_3 + (int)local_74 * 2 + -2;
            if (!bVar33) {
              pWVar31 = param_3;
            }
            **(undefined1 **)pWVar31 = (char)uVar19;
            pWVar31 = param_3;
          }
        }
        else {
LAB_00408ab2:
          if (local_74 == (WCHAR *)0x0) {
            puVar25 = *(undefined2 **)local_64;
            pWVar31 = local_64 + 2;
            local_64 = pWVar31;
          }
          else {
            pWVar31 = (WCHAR *)((int)local_74 + -1);
            pWVar30 = param_3 + (int)local_74 * 2 + -2;
            if (pWVar31 == (WCHAR *)0x0) {
              pWVar30 = param_3;
            }
            puVar25 = *(undefined2 **)pWVar30;
          }
          *puVar25 = (short)uVar19;
        }
      }
      else {
LAB_00408743:
        if (local_74 == (WCHAR *)0x0) goto LAB_0040874f;
        pWVar31 = (WCHAR *)((int)local_74 + -1);
        pWVar30 = param_3 + (int)local_74 * 2 + -2;
        if (pWVar31 == (WCHAR *)0x0) {
          pWVar30 = param_3;
        }
        **(ulong **)pWVar30 = uVar19;
      }
    }
  }
  else {
    if (local_40 == (WCHAR *)0x0) {
      uVar36 = FUN_00410290((char *)pWVar31,&local_2c,(uint)local_78);
      if (pWVar31 == local_2c) goto LAB_00408dd9;
      if (((uint)local_5c & 0x80) != 0) goto LAB_00405902;
    }
    else {
      uVar36 = FUN_00410550((char *)pWVar31,&local_2c,(uint)local_78);
      if (pWVar31 == local_2c) {
LAB_00408dd9:
        local_74 = pWVar31;
        puVar27 = local_3c;
        if (local_4c != -1) {
          while (puVar27 != (uint *)0x0) {
            puVar4 = (uint *)puVar27[1];
            free(puVar27);
            puVar27 = puVar4;
          }
          if (local_50 != (WCHAR *)0x0) {
            free(*(void **)local_50);
            local_50[0] = L'\0';
            local_50[1] = L'\0';
          }
          free(pWVar31);
          return local_4c;
        }
        goto LAB_00405e60;
      }
      if (((uint)local_5c & 0x80) != 0) goto LAB_004067df;
    }
    if (local_74 == (WCHAR *)0x0) {
      pWVar31 = *(WCHAR **)local_64;
      local_64 = local_64 + 2;
    }
    else {
      pWVar31 = param_3 + (int)local_74 * 2 + -2;
      if (local_74 == (WCHAR *)0x1) {
        pWVar31 = param_3;
      }
      pWVar31 = *(WCHAR **)pWVar31;
    }
    *(undefined8 *)pWVar31 = uVar36;
  }
  goto LAB_00406643;
joined_r0x004078eb:
  while (puVar27 != (uint *)0x0) {
    puVar4 = (uint *)puVar27[1];
    free(puVar27);
    puVar27 = puVar4;
  }
  goto LAB_004058c1;
LAB_004067a6:
LAB_00405867:
  if ((WCHAR *)(uint)bVar10 != pWVar28) {
    if ((param_1[0x802] & L'\x01') == L'\0') {
      ungetc((int)pWVar28,*(FILE **)param_1);
      param_1 = extraout_ECX_08;
    }
    else {
      iVar12 = *(int *)(param_1 + 0x804);
      *(WCHAR **)(param_1 + iVar12 * 2 + 2) = pWVar28;
      *(int *)(param_1 + 0x804) = iVar12 + 1;
    }
    local_74 = param_1;
    puVar27 = local_3c;
    if (local_4c != -1) goto joined_r0x004058a9;
    goto LAB_00405e60;
  }
  local_40 = (WCHAR *)0x0;
  goto LAB_00405902;
code_r0x0040590d:
  if (local_40 != (WCHAR *)0x0) {
    do {
      uVar13 = FUN_004056b0(pWVar31,&local_38);
      iVar12 = isspace(uVar13);
      pWVar31 = extraout_ECX_01;
    } while (iVar12 != 0);
    pWVar31 = extraout_ECX_01;
    if (uVar13 != 0xffffffff) {
      if ((param_1[0x802] & L'\x01') == L'\0') {
        ungetc(uVar13,*(FILE **)param_1);
        pWVar31 = extraout_ECX_66;
      }
      else {
        iVar12 = *(int *)(param_1 + 0x804);
        *(uint *)(param_1 + iVar12 * 2 + 2) = uVar13;
        *(int *)(param_1 + 0x804) = iVar12 + 1;
        pWVar31 = param_1;
      }
    }
  }
  local_74 = pWVar31;
  puVar27 = local_3c;
  if (local_4c == -1) {
LAB_00405e60:
    FUN_004054e0(local_74,&local_30);
    return -1;
  }
  while (puVar27 != (uint *)0x0) {
    puVar4 = (uint *)puVar27[1];
    free(puVar27);
    puVar27 = puVar4;
  }
  if (local_50 == (WCHAR *)0x0) goto LAB_004058d9;
  goto LAB_004058c9;
joined_r0x004058a9:
  while (puVar27 != (uint *)0x0) {
    puVar4 = (uint *)puVar27[1];
    free(puVar27);
    puVar27 = puVar4;
  }
  goto LAB_004058c1;
LAB_004070c3:
  if (iVar12 == 1) {
    local_60 = local_60 + 1;
    pWVar31 = pWVar30;
    if ((pWVar30 == (WCHAR *)0x0) && (((uint)local_5c & 0x600) != 0)) {
      pWVar16 = (WCHAR *)((int)local_68 * 2);
      pWVar21 = pWVar16;
      if (local_60 == (WCHAR *)(*(int *)local_50 + (int)pWVar16)) {
        while (pvVar20 = realloc(*(void **)local_50,(int)pWVar21 * 2), pvVar20 == (void *)0x0) {
          if (pWVar21 <= (WCHAR *)((int)local_68 + 1)) {
            if (((uint)local_5c & 0x400) == 0) {
              local_50 = (WCHAR *)0x0;
              pbVar3 = (byte *)(*(int *)pWVar29 + -2 + (int)pWVar16);
              pbVar3[0] = 0;
              pbVar3[1] = 0;
            }
LAB_00409084:
            iVar12 = FUN_00405560((undefined4 *)local_50,(int *)&local_3c,&local_30);
            return iVar12;
          }
          pWVar21 = (WCHAR *)((int)local_68 + 1);
        }
        *(void **)local_50 = pvVar20;
        local_60 = (WCHAR *)((int)pvVar20 + (int)pWVar16);
        pWVar31 = local_50;
        local_68 = pWVar21;
      }
    }
    if ((0 < (int)local_54) && (local_54 = (WCHAR *)((int)local_54 + -1), local_54 == (WCHAR *)0x0))
    goto LAB_00407125;
    pWVar28 = (WCHAR *)FUN_004056b0(pWVar31,&local_38);
    pWVar31 = extraout_ECX_44;
    if (pWVar28 == (WCHAR *)0xffffffff) goto LAB_00407125;
    goto LAB_00406ba1;
  }
  piVar15 = _errno();
  *piVar15 = 0x2a;
  local_74 = extraout_ECX_91;
  puVar27 = local_3c;
  if (local_4c == -1) goto LAB_00405e60;
  while (puVar27 != (uint *)0x0) {
    puVar4 = (uint *)puVar27[1];
    free(puVar27);
    puVar27 = puVar4;
  }
LAB_004058c1:
  if (local_50 != (WCHAR *)0x0) {
LAB_004058c9:
    free(*(void **)local_50);
    local_50[0] = L'\0';
    local_50[1] = L'\0';
  }
LAB_004058d9:
  pWVar28 = local_30;
LAB_004058dd:
  free(pWVar28);
  return local_4c;
}

