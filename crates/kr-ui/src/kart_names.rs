//! Authentic official Simplified Chinese (世纪天成 PopKart CN) and English kart display
//! names for all 414 playable karts, derived from `KartRider/zeta/cn/shop/data/item.xml`
//! and cross-checked against community/colloquial CN PopKart naming (e.g. 熊猫 G3, 黑骑士 SR, 飓风 SR).

/// Sorted by `kart_id`: `(kart_id, cn_name, en_name)`.
pub const KART_NAMES_BY_ID: &[(i16, &str, &str)] = &[
    (0, "新手练习车", "Practice Kart"), // practice0
    (1, "爆烈 C1", "Burst C1"), // burst1
    (2, "爆烈 E2", "Burst E2"), // burst2
    (3, "爆烈 G3", "Burst G3"), // burst3
    (4, "爆烈 R4", "Burst R4"), // burst4
    (5, "爆烈 PRO", "Burst PRO"), // burst5
    (6, "尖锋 C1", "Saber C1"), // saber1
    (7, "尖锋 E2", "Saber E2"), // saber2
    (8, "尖锋 G3", "Saber G3"), // saber3
    (9, "尖锋 R4", "Saber R4"), // saber4
    (10, "尖锋 PRO", "Saber PRO"), // saber5
    (11, "棉花糖 C1", "Cotton C1"), // cotton1
    (12, "棉花糖 E2", "Cotton E2"), // cotton2
    (13, "棉花糖 G3", "Cotton G3"), // cotton3
    (14, "棉花糖 R4", "Cotton R4"), // cotton4
    (15, "棉花糖 PRO", "Cotton PRO"), // cotton5
    (16, "合金 C1", "Solid C1"), // solid1
    (17, "合金 E2", "Solid E2"), // solid2
    (18, "合金 G3", "Solid G3"), // solid3
    (19, "合金 R4", "Solid R4"), // solid4
    (20, "合金 PRO", "Solid PRO"), // solid5
    (21, "马拉松 C1", "Marathon C1"), // marathon1
    (22, "马拉松 E2", "Marathon E2"), // marathon2
    (23, "马拉松 G3", "Marathon G3"), // marathon3
    (24, "马拉松 R4", "Marathon R4"), // marathon4
    (25, "马拉松 PRO", "Marathon PRO"), // marathon5
    (26, "龟龟车", "TURTLE 1"), // turtle1
    (27, "经典敞篷跑车", "LODI 1"), // lodi1
    (28, "章鱼车", "OCTOPUS 1"), // octopus1
    (29, "野马敞篷跑车", "LODI 2"), // lodi2
    (30, "校车", "SCHOOL 1"), // school1
    (31, "飞碟车 R4", "NORDIC 1"), // nordic1
    (32, "圣诞车", "RUDOLF 1"), // rudolf1
    (33, "马桶车", "Toilet Kart"), // pot1
    (34, "LoveMe 摇篮车", "LOVELOVE 1"), // lovelove1
    (35, "方程式 R4-Bigi", "KTF 1"), // ktf1
    (36, "幸福雏菊车 PRO", "LOVELOVE 2"), // lovelove2
    (37, "纯洁百合车 PRO", "LOVELOVE 3"), // lovelove3
    (38, "热情玫瑰车 PRO", "LOVELOVE 4"), // lovelove4
    (39, "思念波斯菊车 PRO", "LOVELOVE 5"), // lovelove5
    (40, "求爱郁金香车 PRO", "LOVELOVE 6"), // lovelove6
    (41, "忠诚向日葵车 PRO", "LOVELOVE 7"), // lovelove7
    (42, "CokePlay R4", "COKE 1"), // coke1
    (43, "CokePlay PRO-S", "COKE 2"), // coke2
    (44, "老爷车", "DRMAD 1"), // drmad1
    (45, "灵动敞篷跑车", "LODI 3"), // lodi3
    (46, "宝宝专用车 PRO", "PCCAFE 1"), // pccafe1
    (47, "皮蛋专用车 PRO", "PCCAFE 2"), // pccafe2
    (48, "黑妞专用车 PRO", "PCCAFE 3"), // pccafe3
    (49, "艾尔迪", "PCCAFE 4"), // pccafe4
    (50, "胖墩专用车 PRO", "PCCAFE 5"), // pccafe5
    (51, "蓝蓝卡丁车", "PCCAFE 6"), // pccafe6
    (52, "小强卡丁车", "PCCAFE 7"), // pccafe7
    (53, "小乖专用车 PRO", "PCCAFE 8"), // pccafe8
    (54, "等离子 FT", "Plasma FT"), // plasma1
    (55, "天行者 R4", "INFECTOR 1"), // infector1
    (56, "特级龟龟", "TURTLE 2"), // turtle2
    (57, "章鱼王", "OCTOPUS 2"), // octopus2
    (58, "无敌马桶车 PRO", "Super Toilet PRO"), // pot2
    (59, "等离子 PT", "Plasma PT"), // plasma2
    (60, "Na PRO", "KTF 2"), // ktf2
    (61, "放映机 PRO-SE", "MEGABOX 1"), // megabox1
    (62, "兔兔车", "RABBIT 1"), // rabbit1
    (63, "等离子 FXT", "Plasma FXT"), // plasma3
    (64, "纵帆海盗船", "SKUNA 1"), // skuna1
    (65, "MINI PRO", "MINI COOPER 1"), // miniCooper1
    (66, "MINI PRO-A", "MINI COOPER 2"), // miniCooper2
    (67, "MINI PRO-B", "MINI COOPER 3"), // miniCooper3
    (68, "MINI PRO-X", "MINI COOPER 4"), // miniCooper4
    (69, "CokePlay PRO-X", "COKE 3"), // coke3
    (70, "等离子 PXT", "Plasma PXT"), // plasma4
    (71, "工程车", "INDUST 1"), // indust1
    (72, "圣诞车 R4", "RUDOLF 2"), // rudolf2
    (73, "跑跑卡丁车 PRO", "PASAN 1"), // pasan1
    (74, "六代概念车", "Proto Six PRO"), // protosix1
    (75, "胶鞋车 PRO", "FLUBBER 1"), // flubber1
    (76, "约会花篮车 R4", "LOVELOVE 8"), // lovelove8
    (77, "CokePlay PRO-W", "COKE 4"), // coke4
    (78, "现代 Pony", "HYUNDAI 1"), // hyundai1
    (79, "起亚 Pride", "HYUNDAI 2"), // hyundai2
    (80, "龟龟车 E2", "TURTLE 1"), // turtle1
    (81, "章鱼车 E2", "OCTOPUS 1"), // octopus1
    (82, "棉花糖 SR", "Cotton SR"), // cotton6
    (83, "呜呜祖拉", "ADBO 1"), // adbo1
    (84, "概念车 SR", "Proto Six SR"), // protosix2
    (85, "加农炮 SR", "CANNON 1"), // cannon1
    (86, "皮蛋 5.5", "PCCAFE 9"), // pccafe9
    (87, "黑妞 5.5", "PCCAFE 10"), // pccafe10
    (88, "蓝蓝 5.5", "PCCAFE 11"), // pccafe11
    (89, "小强 5.5", "PCCAFE 12"), // pccafe12
    (90, "宝宝 5.5", "PCCAFE 13"), // pccafe13
    (91, "葱头 5.5", "PCCAFE 14"), // pccafe14
    (92, "小乖 5.5", "PCCAFE 15"), // pccafe15
    (93, "胖墩 5.5", "PCCAFE 16"), // pccafe16
    (94, "奇奇 5.5", "PCCAFE 17"), // pccafe17
    (95, "爆烈 SR", "Burst SR"), // burst6
    (96, "CokePlay SR-T", "COKE 5"), // coke5
    (97, "喵咪 SR", "CAT 1"), // cat1
    (98, "胶鞋车 SR", "FLUBBER 2"), // flubber2
    (99, "MINI COOPER-SS", "MINI COOPER 5"), // miniCooper5
    (100, "熊猫 G3", "Panda G3"), // panda1
    (101, "猎豹敞篷跑车", "LODI 4"), // lodi4
    (102, "玉兔 SR", "RABBIT 2"), // rabbit2
    (103, "合金 SR", "Solid SR"), // solid6
    (104, "电磁王 SR", "DIMENTER 1"), // dimenter1
    (105, "起亚敞篷跑车", "HYUNDAI 3"), // hyundai3
    (106, "方程式赛车 SR-T", "FORMULA 1"), // formula1
    (107, "MCDonald SR", "MCDONALD 1"), // mcdonald1
    (108, "梦幻 SR", "SWEEPI 1"), // sweepi1
    (109, "方程式赛车 SR-LE", "FORMULA 2"), // formula2
    (110, "爆烈 SR-Z", "Burst SR-Z"), // burst7
    (111, "马拉松 SR", "Marathon SR"), // marathon6
    (112, "红鼻驯鹿车 R4", "RUDOLF 3"), // rudolf3
    (113, "红鼻驯鹿车 SR", "RUDOLF 4"), // rudolf4
    (114, "棉花糖 SRX-9", "Cotton SRX-9"), // cotton7
    (115, "猫头鹰 SR", "OWL"), // owl
    (116, "疯狂老爷车 R4", "DRMAD 2"), // drmad2
    (117, "尖锋 SR", "Saber SR"), // saber6
    (118, "魔力花篮车 R4", "LOVELOVE 9"), // lovelove9
    (119, "福猪迎祥车 R4", "PIG 1"), // pig1
    (120, "金猪祈福车 R4", "PIG 2"), // pig2
    (121, "雷霆 R4", "Boxster R4"), // boxter1
    (122, "福猪迎祥车 SR", "PIG 3"), // pig3
    (123, "金猪祈福车 SR", "PIG 4"), // pig4
    (124, "校车 R4", "SCHOOL 2"), // school2
    (125, "魔力花篮车 SR", "LOVELOVE 10"), // lovelove10
    (126, "现代酷派 SR", "HYUNDAI 4"), // hyundai4
    (127, "宝岛 G3", "SOLID 7"), // solid7
    (128, "马拉松 SR-T3", "Marathon SR-T3"), // marathon7
    (129, "鲨鱼 SR", "HOVER 1"), // hover1
    (130, "无敌马桶车 R4", "Super Toilet R4"), // pot1
    (131, "超级少年商务车", "SUPER JUNIOR T 1"), // superJuniorT1
    (132, "疯狂老爷车 SR", "DRMAD 3"), // drmad3
    (133, "小绵羊 PRO", "SCOOTER"), // scooter
    (134, "疾风 R4", "VISE 1"), // vise1
    (135, "棉花糖SR烈焰版", "Cotton SR Flame"), // cotton6_w
    (136, "棉花糖SR至尊版", "Cotton SR Supreme"), // cotton6_s
    (137, "净化器", "PURIFIER 1"), // purifier1
    (138, "方程式 SR-Z", "FORMULA 3"), // formula3
    (139, "棉花糖SR极光版", "Cotton SR Aurora"), // cotton6_b
    (140, "威龙 SR", "Storm SR"), // storm1
    (141, "龙舟车 R4", "DRAGON 1"), // dragon1
    (142, "天行者 SR", "INFECTOR 2"), // infector2
    (143, "合金 PRO", "SOLID 5 2"), // solid5_2
    (144, "宝岛 G3-LE", "COTTON 3LE"), // cotton3LE
    (145, "合金 R4-LE", "SOLID 4LE"), // solid4LE
    (146, "小飞侠 SR", "BIKE 1"), // bike1
    (147, "烈焰飞侠 SR", "BIKE 2"), // bike2
    (148, "合金PRO限定版", "SOLID 5 2LE"), // solid5_2LE
    (149, "棉花糖SR绝影版", "Cotton SR Shadow"), // cotton6_e
    (150, "猎鹰 SR", "BIKE 3"), // bike3
    (151, "正义 SR", "Justice SR"), // justice
    (152, "正义 R4", "JUSTICE 2"), // justice2
    (153, "工程车 PRO", "INDUST 1"), // indust1
    (154, "工程车 PRO特别版", "INDUST 2"), // indust2
    (155, "龟龟车 PRO", "TURTLE 3"), // turtle3
    (156, "踏板车 SR", "BIKE 4"), // bike4
    (157, "小绵羊 SR", "BIKE 5"), // bike5
    (158, "大头狗黄包车 SR", "DOG 1"), // dog1
    (159, "熊猫 PRO", "Panda PRO"), // panda2
    (160, "龟龟车 SR", "TURTLE 4"), // turtle4
    (161, "踏板车 R4", "SCOOTER 2"), // scooter2
    (162, "爆烈 SR-W", "BURST 6 W"), // burst6_w
    (163, "正义 R4-A", "JUSTICE 3"), // justice3
    (164, "三星 M618 PRO", "ANYCALL 1"), // anycall1
    (165, "三星 M618 Pro S型", "ANYCALL 1 S"), // anycall1_s
    (166, "三星 M618 Pro W型", "ANYCALL 1 A"), // anycall1_a
    (167, "清雪机 SR", "FREEZER 1"), // freezer1
    (168, "玉兔 R4", "RABBIT 3"), // rabbit3
    (169, "章鱼车 PRO", "OCTOPUS 2"), // octopus2
    (170, "方程式赛车 PRO", "FORMULA 4"), // formula4
    (171, "棉花糖PRO限定版", "COTTON 5LE"), // cotton5LE
    (172, "威龙 SR SE", "Storm SR SE"), // storm2
    (173, "工程车 SR", "INDUST 3"), // indust3
    (174, "标致敞篷 207", "PEUZEOT 207CC"), // peuzeot207cc
    (175, "小绵羊 R4", "BIKE 6"), // bike6
    (176, "爆烈 R4-Z", "BURST 8"), // burst8
    (177, "棉花糖 R4-SE", "COTTON 8"), // cotton8
    (178, "章鱼王 SR", "OCTOPUS 3"), // octopus3
    (179, "南瓜车", "PUMPKIN"), // pumpkin
    (180, "筋斗云", "CLOUD 1"), // cloud1
    (181, "黄金筋斗云", "CLOUD 2"), // cloud2
    (182, "放映机 PRO", "MEGABOX 2"), // megabox2
    (183, "闪电侠 SR", "Curvy SR"), // curvy1
    (184, "疾风 PRO", "VISE 2"), // vise2
    (185, "无敌马桶车 PRO", "Super Toilet PRO"), // pot2
    (186, "捍卫者 SR", "Guardian SR"), // guardian1
    (187, "皮蛋 SR", "PCCAFE 18"), // pccafe18
    (188, "黑妞 SR", "PCCAFE 19"), // pccafe19
    (189, "蓝蓝 SR", "PCCAFE 20"), // pccafe20
    (190, "小强 SR", "PCCAFE 21"), // pccafe21
    (191, "宝宝 SR", "PCCAFE 22"), // pccafe22
    (192, "葱头 SR", "PCCAFE 23"), // pccafe23
    (193, "小乖 SR", "PCCAFE 24"), // pccafe24
    (194, "胖墩 SR", "PCCAFE 25"), // pccafe25
    (195, "奇奇 SR", "PCCAFE 26"), // pccafe26
    (196, "红鼻驯鹿车 PRO", "RUDOLF 5"), // rudolf5
    (197, "黄金捍卫者 SR", "Gold Guardian SR"), // guardian2
    (198, "终结者 SR", "BIKE 7"), // bike7
    (199, "极地雪橇车 PRO", "SNOW MOBILE 1"), // snowMobile1
    (200, "F6-SR", "FORMULA 5"), // formula5
    (201, "捍卫者 PRO", "GUARDIAN 3"), // guardian3
    (202, "极地雪橇车 SR", "SNOW MOBILE 2"), // snowMobile2
    (203, "大头狗黄包车 PRO", "DOG 2"), // dog2
    (204, "爆烈PRO限量版", "BURST 9"), // burst9
    (205, "马拉松 R4-X", "MARATHON 8"), // marathon8
    (206, "大头狗黄包车 R4", "DOG 3"), // dog3
    (207, "标致敞篷 R4", "PEUZEOT 207CC 2"), // peuzeot207cc2
    (208, "舞狮车 PRO", "LIONMASK 1"), // lionmask1
    (209, "机械熊猫 PRO", "Mecha Panda PRO"), // panda3
    (210, "等离子 SR", "Plasma SR"), // plasma5
    (211, "方程式PRO特别款", "FORMULA 6"), // formula6
    (212, "魔力花篮车 E2", "LOVELOVE 11"), // lovelove11
    (213, "狮王车 SR", "LION 1"), // lion1
    (214, "猎鹰 SR SE", "BIKE 8"), // bike8
    (215, "概念车 SRX", "Proto Six SRX"), // protosix3
    (216, "约会花篮车 PRO", "LOVELOVE 12"), // lovelove12
    (217, "捍卫者PRO黄金版", "GUARDIAN 4"), // guardian4
    (218, "跑鞋车 SR", "SHOE 1"), // shoe1
    (219, "天浪 SR", "Skywave SR"), // bike9
    (220, "等离子 SR-T", "Plasma SR-T"), // plasma6
    (221, "尖锋 PRO-G型", "Saber PRO-G"), // saber7
    (222, "终结者 PRO", "BIKE 10"), // bike10
    (223, "狮王车 PRO", "LION 2"), // lion2
    (224, "标致敞篷 407", "PEUZEOT 407"), // peuzeot407
    (225, "雷霆 PRO", "Boxster PRO"), // boxter2
    (226, "小飞侠 PRO", "BIKE 11"), // bike11
    (227, "跑鞋车 PRO", "SHOE 2"), // shoe2
    (228, "猫头鹰车 PRO", "OWL 2"), // owl2
    (229, "闪电侠 SR SE", "CURVY 2"), // curvy2
    (230, "天浪 SR-SE", "Skywave SR-SE"), // bike12
    (231, "烈焰飞侠 PRO", "BIKE 13"), // bike13
    (232, "黑条纹卡丁车 R4", "PRACTICE R 4"), // practiceR4
    (233, "棉花糖PRO极限版", "COTTON 9"), // cotton9
    (234, "龙舟车 PRO", "DRAGON 2"), // dragon2
    (235, "幻影 SR", "Sprint SR"), // sprint
    (236, "龙舟车 PRO", "DRAGON 2"), // dragon2
    (237, "军用吉普车 SR", "JEEP"), // jeep
    (238, "魔怪 PRO", "Monster PRO"), // monster1
    (239, "魔怪 PRO-W型", "MONSTER 2"), // monster2
    (240, "冲锋战士 SR", "VENGER"), // venger
    (241, "龙车 PRO", "DRAGON 3"), // dragon3
    (242, "雷霆 PRO-S型", "BOXTER 3"), // boxter3
    (243, "龙车 SR", "DRAGON 4"), // dragon4
    (244, "金猪祈福车 PRO", "PIG 5"), // pig5
    (245, "军用吉普车 SR MP", "JEEP 2"), // jeep2
    (246, "冲锋战士SR勇士版", "VENGER 2"), // venger2
    (247, "鲨鱼 SR-SE", "HOVER 2"), // hover2
    (248, "YAMAHA PRO", "BIKE 14"), // bike14
    (249, "马拉松 PRO-X", "MARATHON 9"), // marathon9
    (250, "黄金龙车 SR", "DRAGON 5"), // dragon5
    (251, "量子火", "QUANTUM 1"), // quantum1
    (252, "军用吉普车 PRO", "JEEP 3"), // jeep3
    (253, "蓝色跑鞋车 PRO", "SHOE 3"), // shoe3
    (254, "黄金龙车 PRO", "DRAGON 6"), // dragon6
    (255, "凤凰车 PRO", "PHOENIX 1"), // phoenix1
    (256, "刀锋 SR", "Sheffer SR"), // sheffer1
    (257, "黑骑士 PRO", "Black Knight PRO"), // slrPro1
    (258, "猎鹰 PRO", "BIKE 15"), // bike15
    (259, "蜘蛛 SR", "SPIDER 1"), // spider1
    (260, "南瓜车 PRO", "HALLOWEEN 1"), // halloween1
    (261, "闪电侠 PRO", "CURVY 3"), // curvy3
    (262, "南瓜车 SR", "HALLOWEEN 2"), // halloween2
    (263, "甜蜜情侣车 PRO", "Couple PRO"), // couple1
    (264, "甜蜜情侣车 SR", "Couple SR"), // couple2
    (265, "月影敞篷跑车", "LODI 5"), // lodi5
    (266, "驯鹿车SR冰晶版", "RUDOLF 6"), // rudolf6
    (267, "冰点驯鹿车 PRO", "RUDOLF 7"), // rudolf7
    (268, "极地雪橇车 SE", "SNOW MOBILE 3"), // snowMobile3
    (269, "魔怪 PRO-XE", "MONSTER 3"), // monster3
    (270, "Fabia晶锐 PRO", "FABIA"), // fabia
    (271, "方程式 X G3", "FORMULA 7"), // formula7
    (272, "魔怪 PRO-Z", "MONSTER 4"), // monster4
    (273, "威豪 SR", "MASTER 1"), // master1
    (274, "天浪 PRO", "Skywave PRO"), // bike16
    (275, "威豪 PRO", "MASTER 2"), // master2
    (276, "跑鞋车 G3", "SHOE 4"), // shoe4
    (277, "正义 SR-W型", "JUSTICE 4"), // justice4
    (278, "刀锋 SR LE", "SHEFFER 2"), // sheffer2
    (279, "筋斗云 SR", "CLOUD 3"), // cloud3
    (280, "威猛 SR", "QUANTUM 2"), // quantum2
    (281, "幽灵闪电侠 PRO", "CURVY 4"), // curvy4
    (282, "花篮小绵羊 PRO", "BIKE 17"), // bike17
    (283, "ACER INTEL SR", "ACER 1"), // acer1
    (284, "校车PRO特制版", "SCHOOL 3"), // school3
    (285, "等离子 EXT", "Plasma EXT"), // plasma7
    (286, "狮王车 R4", "LION 3"), // lion3
    (287, "鲨鱼车 R4", "HOVER 3"), // hover3
    (288, "威豪 PRO-SE", "MASTER 3"), // master3
    (289, "FROG-4WDS", "FROG 1"), // frog1
    (290, "棉花糖 R4-RX", "COTTON 10"), // cotton10
    (291, "风刃 LE", "BIKE 18"), // bike18
    (292, "风刃", "BIKE 19"), // bike19
    (293, "迅影 PRO", "BIKE 20"), // bike20
    (294, "加农炮 G3", "CANNON 2"), // cannon2
    (295, "星级合金 SR", "SOLID 8"), // solid8
    (296, "雷霆 SR", "Boxster SR"), // boxter4
    (297, "游侠 SR", "Paragon SR"), // paragon1
    (298, "黑鲨 SR", "Black Shark SR"), // blackShark
    (299, "飓风 SR", "Hurricane SR"), // zeno1
    (300, "精灵之翼", "NYMPHWING 1"), // nymphwing1
    (301, "龙舟车 SR", "DRAGON 7"), // dragon7
    (302, "棉花糖 Z7", "Cotton Z7"), // cotton11
    (303, "夜精灵 SR", "Night Eagle SR"), // nightEagle1
    (304, "棉花糖 Z7-E", "Cotton Z7-E"), // cotton12
    (305, "黑鲨 SR-LE", "Black Shark SR-LE"), // blackShark2
    (306, "熊猫 SR", "Panda SR"), // panda4
    (307, "快艇 SR", "CRUZ 1"), // cruz1
    (308, "皮蛋毁灭者 SR", "BATTLE 1"), // battle1
    (309, "飞行兔 Z7", "RABBIT 4"), // rabbit4
    (310, "夜精灵SR魅影版", "NIGHT EAGLE 2"), // nightEagle2
    (311, "爆烈 Z7", "Burst Z7"), // burst10
    (312, "金猪鸿运车SR", "PIG 6"), // pig6
    (313, "博特 Z7", "VOLT"), // volt
    (314, "魔鞋 SR", "SHOE 5"), // shoe5
    (315, "超级南瓜车 Z7", "HALLOWEEN 3"), // halloween3
    (316, "皮蛋毁灭者 PRO", "BATTLE 2"), // battle2
    (317, "校车 PRO 豪华版", "SCHOOL 4"), // school4
    (318, "疾风 SR", "VISE 3"), // vise3
    (319, "喵咪 Z7", "CAT 2"), // cat2
    (320, "烈焰熊猫 SR", "Flame Panda SR"), // panda5
    (321, "命运箱", "DUMMY BOX"), // dummyBox
    (322, "河马 Z7", "HIPPO 1"), // hippo1
    (323, "红鼻驯鹿车 E2", "RUDOLF 8"), // rudolf8
    (324, "梦幻 SR 圣诞版", "SWEEPI 2"), // sweepi2
    (325, "夜鹰 SR", "BIKE 21"), // bike21
    (326, "风翼 Z7 黄金版", "Gold Wind Wing Z7"), // bike22
    (327, "风翼 Z7", "Wind Wing Z7"), // bike23
    (328, "尖锋 SR 地狱火", "Saber SR Hellfire"), // saber8
    (329, "黑骑士 SR", "Black Knight SR"), // slrPro2
    (330, "爆龙 SR", "FIRECRACKER 1"), // firecracker1
    (331, "宝岛 SR", "SOLID 9"), // solid9
    (332, "狂野战车 SR", "JEEP 4"), // jeep4
    (333, "蜜蜂车 SR", "HONEY 1"), // honey1
    (334, "特勤战车 SR", "SWAT"), // swat
    (335, "蔷薇骑士 SR", "BIKE 24"), // bike24
    (336, "钢铁宝宝 SR", "BATTLE 3"), // battle3
    (337, "丫丫 SR", "DUCK 1"), // duck1
    (338, "红莲 SR", "Blitz SR"), // blitz
    (339, "魔怪 SR", "Monster SR"), // monster5
    (340, "魔怪 SR-W", "Monster SR-W"), // monster6
    (341, "皮蛋追击者", "PRISON 1"), // prison1
    (342, "宝宝毁灭者 SR", "BATTLE 4"), // battle4
    (343, "宝宝追击者", "PRISON 2"), // prison2
    (344, "幻翼 SR", "DARK WING 1"), // darkWing1
    (345, "MINI COOPER", "MINI COOPER 6"), // miniCooper6
    (346, "MINI COOPER-B", "MINI COOPER 7"), // miniCooper7
    (347, "MINI COOPER-X", "MINI COOPER 8"), // miniCooper8
    (348, "爱国者 SR", "AIGO 1"), // aigo1
    (349, "复仇者 SR", "FORMULA 8"), // formula8
    (350, "喜鹊 SR", "BIRD 1"), // bird1
    (351, "乌鸦 SR", "BIRD 2"), // bird2
    (352, "乌鸦 SR(网吧)", "BIRD 2"), // bird2
    (353, "蔷薇骑士 Z7", "White Angel Z7"), // whiteAngel
    (354, "威龙 Z7", "Storm Z7"), // STORM_Z7
    (355, "威龙 Z7 GT", "Storm Z7 GT"), // STORM_Z7GT
    (356, "威龙 Z7-N", "Storm Z7-N"), // STORM_Z7N
    (357, "尖锋 Z7-GT", "Saber Z7-GT"), // saber_z7gt
    (358, "等离子 K7", "Plasma K7"), // plasma_exv
    (359, "幻影 Z7", "Sprinter Z7"), // sprinter_z7
    (360, "幻翼 Z7", "DARK WING 2"), // darkWing2
    (361, "尖锋 Z7", "Saber Z7"), // saber9
    (362, "胶鞋车 Z7", "FLUBBER 7"), // flubber7
    (363, "海盗船 Z7", "Skuna Z7"), // skuna7
    (364, "黄金海盗船 Z7", "Gold Skuna Z7"), // skuna7GT
    (365, "风翼 Z7-N", "BIKE 26"), // bike26
    (366, "黄金捍卫者SR", "Gold Guardian SR"), // guardian_sr_pc
    (367, "甜蜜情侣车 Z7", "LoveMe Z7"), // loveme_z7
    (368, "毒刺 Z7-GT", "Spike Z7-GT"), // spike7_GT
    (369, "毒刺 Z7", "Spike Z7"), // spike7
    (370, "海盗船 Z7-N", "SKUNA 7 N"), // skuna7_N
    (371, "魅影敞篷跑车", "LODI 6 Z 7VENTUS"), // lodi6_Z7ventus
    (372, "正义 Z7", "Justice Z7"), // justice_Z7
    (373, "正义 Z7-S", "Justice Z7-S"), // justice_Z7GT
    (374, "HelloKitty Z7", "HELLO KITTY Z 7"), // HelloKitty_Z7
    (375, "陆战舰 Z7", "Brutus Z7"), // Brutus_Z7
    (376, "风翼 Z7 墨金版", "BIKE 25"), // bike25
    (377, "海盗船 Z7(网吧)", "SKUNA 7 PC"), // skuna7_pc
    (378, "合金 Z7", "Solid Z7"), // solid_z7
    (379, "凯蒂猫 Z7-I", "HELLO KITTY I"), // HelloKitty_I
    (380, "闪电侠 Z7", "Curvy Z7"), // curvy_Z7
    (381, "KEG-Z7", "KEG Z 7"), // keg_Z7
    (382, "凯蒂猫 Z7-S", "HELLO KITTY S"), // HelloKitty_S
    (383, "Redfoot Z7", "REDFOOT Z 7"), // redfoot_Z7
    (384, "校车 SR", "SCHOOL 5"), // school5
    (385, "丫丫 Z7", "DUCK 2"), // duck2
    (386, "大魔王", "CHIMERA 1"), // chimera1
    (387, "尖锋 6.5", "Saber 6.5"), // saber10
    (388, "黄金兔 SR", "RABBIT 5"), // rabbit5
    (389, "夜鹰 Z7", "BIKE 27"), // bike27
    (390, "疾影 SR", "ZENITH 1"), // zenith1
    (391, "狂野战车 Z7", "JEEP 5"), // jeep5
    (392, "方程式 Z7", "FORMULA 9"), // formula9
    (393, "贵族丫丫 Z7", "DUCK 3"), // duck3
    (394, "特勤战车 Z7", "SWAT 2"), // swat2
    (395, "猕猴 SR", "MONKEY 1"), // monkey1
    (396, "红焰 SR", "FORMULA 10"), // formula10
    (397, "红焰 Z7", "FORMULA 11"), // formula11
    (398, "黑蝙蝠 Z7", "Black Bat Z7"), // blackBat1
    (399, "太阳神 SR", "Horus SR"), // horus1
    (400, "黑蝙蝠 SR", "Black Bat SR"), // blackBat2
    (401, "黑蝙蝠 PRO", "Black Bat PRO"), // blackBat3
    (402, "白马 SR", "HORSE 1"), // horse1
    (403, "黑马 SR", "HORSE 2"), // horse2
    (404, "斑马 SR", "HORSE 3"), // horse3
    (405, "熔岩 Z7", "MAGMA 1"), // magma1
    (406, "X10-SR", "X10-SR"), // blackBat4
    (407, "尖锋 SR-光", "Saber SR Light"), // saber11
    (408, "太极雪车 Z7", "BOBSLEIGH 1"), // bobsleigh1
    (409, "等离子 EXT-W型", "PLASMA 8"), // plasma8
    (410, "游侠 SR XE", "Paragon SR XE"), // paragon2
    (411, "黑蝙蝠 Z7-E", "Black Bat Z7-E"), // blackBat5
    (412, "太阳神 Z7", "Horus Z7"), // horus2
    (415, "游侠 Z7 XE", "Paragon Z7 XE"), // paragon3
];

/// Sorted by lowercase VFS folder: `(folder_lower, cn_name, en_name)`.
pub const KART_NAMES_BY_FOLDER: &[(&str, &str, &str)] = &[
    ("acer1", "ACER INTEL SR", "ACER 1"),
    ("adbo1", "呜呜祖拉", "ADBO 1"),
    ("aigo1", "爱国者 SR", "AIGO 1"),
    ("anycall1", "三星 M618 PRO", "ANYCALL 1"),
    ("anycall1_a", "三星 M618 Pro W型", "ANYCALL 1 A"),
    ("anycall1_s", "三星 M618 Pro S型", "ANYCALL 1 S"),
    ("battle1", "皮蛋毁灭者 SR", "BATTLE 1"),
    ("battle2", "皮蛋毁灭者 PRO", "BATTLE 2"),
    ("battle3", "钢铁宝宝 SR", "BATTLE 3"),
    ("battle4", "宝宝毁灭者 SR", "BATTLE 4"),
    ("bike1", "小飞侠 SR", "BIKE 1"),
    ("bike10", "终结者 PRO", "BIKE 10"),
    ("bike11", "小飞侠 PRO", "BIKE 11"),
    ("bike12", "天浪 SR-SE", "Skywave SR-SE"),
    ("bike13", "烈焰飞侠 PRO", "BIKE 13"),
    ("bike14", "YAMAHA PRO", "BIKE 14"),
    ("bike15", "猎鹰 PRO", "BIKE 15"),
    ("bike16", "天浪 PRO", "Skywave PRO"),
    ("bike17", "花篮小绵羊 PRO", "BIKE 17"),
    ("bike18", "风刃 LE", "BIKE 18"),
    ("bike19", "风刃", "BIKE 19"),
    ("bike2", "烈焰飞侠 SR", "BIKE 2"),
    ("bike20", "迅影 PRO", "BIKE 20"),
    ("bike21", "夜鹰 SR", "BIKE 21"),
    ("bike22", "风翼 Z7 黄金版", "Gold Wind Wing Z7"),
    ("bike23", "风翼 Z7", "Wind Wing Z7"),
    ("bike24", "蔷薇骑士 SR", "BIKE 24"),
    ("bike25", "风翼 Z7 墨金版", "BIKE 25"),
    ("bike26", "风翼 Z7-N", "BIKE 26"),
    ("bike27", "夜鹰 Z7", "BIKE 27"),
    ("bike3", "猎鹰 SR", "BIKE 3"),
    ("bike4", "踏板车 SR", "BIKE 4"),
    ("bike5", "小绵羊 SR", "BIKE 5"),
    ("bike6", "小绵羊 R4", "BIKE 6"),
    ("bike7", "终结者 SR", "BIKE 7"),
    ("bike8", "猎鹰 SR SE", "BIKE 8"),
    ("bike9", "天浪 SR", "Skywave SR"),
    ("bird1", "喜鹊 SR", "BIRD 1"),
    ("bird2", "乌鸦 SR(网吧)", "BIRD 2"),
    ("blackbat1", "黑蝙蝠 Z7", "Black Bat Z7"),
    ("blackbat2", "黑蝙蝠 SR", "Black Bat SR"),
    ("blackbat3", "黑蝙蝠 PRO", "Black Bat PRO"),
    ("blackbat4", "X10-SR", "X10-SR"),
    ("blackbat5", "黑蝙蝠 Z7-E", "Black Bat Z7-E"),
    ("blackshark", "黑鲨 SR", "Black Shark SR"),
    ("blackshark2", "黑鲨 SR-LE", "Black Shark SR-LE"),
    ("blitz", "红莲 SR", "Blitz SR"),
    ("bobsleigh1", "太极雪车 Z7", "BOBSLEIGH 1"),
    ("boxter1", "雷霆 R4", "Boxster R4"),
    ("boxter2", "雷霆 PRO", "Boxster PRO"),
    ("boxter3", "雷霆 PRO-S型", "BOXTER 3"),
    ("boxter4", "雷霆 SR", "Boxster SR"),
    ("brutus_z7", "陆战舰 Z7", "Brutus Z7"),
    ("burst1", "爆烈 C1", "Burst C1"),
    ("burst10", "爆烈 Z7", "Burst Z7"),
    ("burst2", "爆烈 E2", "Burst E2"),
    ("burst3", "爆烈 G3", "Burst G3"),
    ("burst4", "爆烈 R4", "Burst R4"),
    ("burst5", "爆烈 PRO", "Burst PRO"),
    ("burst6", "爆烈 SR", "Burst SR"),
    ("burst6_w", "爆烈 SR-W", "BURST 6 W"),
    ("burst7", "爆烈 SR-Z", "Burst SR-Z"),
    ("burst8", "爆烈 R4-Z", "BURST 8"),
    ("burst9", "爆烈PRO限量版", "BURST 9"),
    ("cannon1", "加农炮 SR", "CANNON 1"),
    ("cannon2", "加农炮 G3", "CANNON 2"),
    ("cat1", "喵咪 SR", "CAT 1"),
    ("cat2", "喵咪 Z7", "CAT 2"),
    ("chimera1", "大魔王", "CHIMERA 1"),
    ("cloud1", "筋斗云", "CLOUD 1"),
    ("cloud2", "黄金筋斗云", "CLOUD 2"),
    ("cloud3", "筋斗云 SR", "CLOUD 3"),
    ("coke1", "CokePlay R4", "COKE 1"),
    ("coke2", "CokePlay PRO-S", "COKE 2"),
    ("coke3", "CokePlay PRO-X", "COKE 3"),
    ("coke4", "CokePlay PRO-W", "COKE 4"),
    ("coke5", "CokePlay SR-T", "COKE 5"),
    ("cotton1", "棉花糖 C1", "Cotton C1"),
    ("cotton10", "棉花糖 R4-RX", "COTTON 10"),
    ("cotton11", "棉花糖 Z7", "Cotton Z7"),
    ("cotton12", "棉花糖 Z7-E", "Cotton Z7-E"),
    ("cotton2", "棉花糖 E2", "Cotton E2"),
    ("cotton3", "棉花糖 G3", "Cotton G3"),
    ("cotton3le", "宝岛 G3-LE", "COTTON 3LE"),
    ("cotton4", "棉花糖 R4", "Cotton R4"),
    ("cotton5", "棉花糖 PRO", "Cotton PRO"),
    ("cotton5le", "棉花糖PRO限定版", "COTTON 5LE"),
    ("cotton6", "棉花糖 SR", "Cotton SR"),
    ("cotton6_b", "棉花糖SR极光版", "Cotton SR Aurora"),
    ("cotton6_e", "棉花糖SR绝影版", "Cotton SR Shadow"),
    ("cotton6_s", "棉花糖SR至尊版", "Cotton SR Supreme"),
    ("cotton6_w", "棉花糖SR烈焰版", "Cotton SR Flame"),
    ("cotton7", "棉花糖 SRX-9", "Cotton SRX-9"),
    ("cotton8", "棉花糖 R4-SE", "COTTON 8"),
    ("cotton9", "棉花糖PRO极限版", "COTTON 9"),
    ("couple1", "甜蜜情侣车 PRO", "Couple PRO"),
    ("couple2", "甜蜜情侣车 SR", "Couple SR"),
    ("cruz1", "快艇 SR", "CRUZ 1"),
    ("curvy1", "闪电侠 SR", "Curvy SR"),
    ("curvy2", "闪电侠 SR SE", "CURVY 2"),
    ("curvy3", "闪电侠 PRO", "CURVY 3"),
    ("curvy4", "幽灵闪电侠 PRO", "CURVY 4"),
    ("curvy_z7", "闪电侠 Z7", "Curvy Z7"),
    ("darkwing1", "幻翼 SR", "DARK WING 1"),
    ("darkwing2", "幻翼 Z7", "DARK WING 2"),
    ("dimenter1", "电磁王 SR", "DIMENTER 1"),
    ("dog1", "大头狗黄包车 SR", "DOG 1"),
    ("dog2", "大头狗黄包车 PRO", "DOG 2"),
    ("dog3", "大头狗黄包车 R4", "DOG 3"),
    ("dragon1", "龙舟车 R4", "DRAGON 1"),
    ("dragon2", "龙舟车 PRO", "DRAGON 2"),
    ("dragon3", "龙车 PRO", "DRAGON 3"),
    ("dragon4", "龙车 SR", "DRAGON 4"),
    ("dragon5", "黄金龙车 SR", "DRAGON 5"),
    ("dragon6", "黄金龙车 PRO", "DRAGON 6"),
    ("dragon7", "龙舟车 SR", "DRAGON 7"),
    ("drmad1", "老爷车", "DRMAD 1"),
    ("drmad2", "疯狂老爷车 R4", "DRMAD 2"),
    ("drmad3", "疯狂老爷车 SR", "DRMAD 3"),
    ("duck1", "丫丫 SR", "DUCK 1"),
    ("duck2", "丫丫 Z7", "DUCK 2"),
    ("duck3", "贵族丫丫 Z7", "DUCK 3"),
    ("dummybox", "命运箱", "DUMMY BOX"),
    ("fabia", "Fabia晶锐 PRO", "FABIA"),
    ("firecracker1", "爆龙 SR", "FIRECRACKER 1"),
    ("flubber1", "胶鞋车 PRO", "FLUBBER 1"),
    ("flubber2", "胶鞋车 SR", "FLUBBER 2"),
    ("flubber7", "胶鞋车 Z7", "FLUBBER 7"),
    ("formula1", "方程式赛车 SR-T", "FORMULA 1"),
    ("formula10", "红焰 SR", "FORMULA 10"),
    ("formula11", "红焰 Z7", "FORMULA 11"),
    ("formula2", "方程式赛车 SR-LE", "FORMULA 2"),
    ("formula3", "方程式 SR-Z", "FORMULA 3"),
    ("formula4", "方程式赛车 PRO", "FORMULA 4"),
    ("formula5", "F6-SR", "FORMULA 5"),
    ("formula6", "方程式PRO特别款", "FORMULA 6"),
    ("formula7", "方程式 X G3", "FORMULA 7"),
    ("formula8", "复仇者 SR", "FORMULA 8"),
    ("formula9", "方程式 Z7", "FORMULA 9"),
    ("freezer1", "清雪机 SR", "FREEZER 1"),
    ("frog1", "FROG-4WDS", "FROG 1"),
    ("guardian1", "捍卫者 SR", "Guardian SR"),
    ("guardian2", "黄金捍卫者 SR", "Gold Guardian SR"),
    ("guardian3", "捍卫者 PRO", "GUARDIAN 3"),
    ("guardian4", "捍卫者PRO黄金版", "GUARDIAN 4"),
    ("guardian_sr_pc", "黄金捍卫者SR", "Gold Guardian SR"),
    ("halloween1", "南瓜车 PRO", "HALLOWEEN 1"),
    ("halloween2", "南瓜车 SR", "HALLOWEEN 2"),
    ("halloween3", "超级南瓜车 Z7", "HALLOWEEN 3"),
    ("hellokitty_i", "凯蒂猫 Z7-I", "HELLO KITTY I"),
    ("hellokitty_s", "凯蒂猫 Z7-S", "HELLO KITTY S"),
    ("hellokitty_z7", "HelloKitty Z7", "HELLO KITTY Z 7"),
    ("hippo1", "河马 Z7", "HIPPO 1"),
    ("honey1", "蜜蜂车 SR", "HONEY 1"),
    ("horse1", "白马 SR", "HORSE 1"),
    ("horse2", "黑马 SR", "HORSE 2"),
    ("horse3", "斑马 SR", "HORSE 3"),
    ("horus1", "太阳神 SR", "Horus SR"),
    ("horus2", "太阳神 Z7", "Horus Z7"),
    ("hover1", "鲨鱼 SR", "HOVER 1"),
    ("hover2", "鲨鱼 SR-SE", "HOVER 2"),
    ("hover3", "鲨鱼车 R4", "HOVER 3"),
    ("hyundai1", "现代 Pony", "HYUNDAI 1"),
    ("hyundai2", "起亚 Pride", "HYUNDAI 2"),
    ("hyundai3", "起亚敞篷跑车", "HYUNDAI 3"),
    ("hyundai4", "现代酷派 SR", "HYUNDAI 4"),
    ("indust1", "工程车 PRO", "INDUST 1"),
    ("indust2", "工程车 PRO特别版", "INDUST 2"),
    ("indust3", "工程车 SR", "INDUST 3"),
    ("infector1", "天行者 R4", "INFECTOR 1"),
    ("infector2", "天行者 SR", "INFECTOR 2"),
    ("jeep", "军用吉普车 SR", "JEEP"),
    ("jeep2", "军用吉普车 SR MP", "JEEP 2"),
    ("jeep3", "军用吉普车 PRO", "JEEP 3"),
    ("jeep4", "狂野战车 SR", "JEEP 4"),
    ("jeep5", "狂野战车 Z7", "JEEP 5"),
    ("justice", "正义 SR", "Justice SR"),
    ("justice2", "正义 R4", "JUSTICE 2"),
    ("justice3", "正义 R4-A", "JUSTICE 3"),
    ("justice4", "正义 SR-W型", "JUSTICE 4"),
    ("justice_z7", "正义 Z7", "Justice Z7"),
    ("justice_z7gt", "正义 Z7-S", "Justice Z7-S"),
    ("keg_z7", "KEG-Z7", "KEG Z 7"),
    ("ktf1", "方程式 R4-Bigi", "KTF 1"),
    ("ktf2", "Na PRO", "KTF 2"),
    ("lion1", "狮王车 SR", "LION 1"),
    ("lion2", "狮王车 PRO", "LION 2"),
    ("lion3", "狮王车 R4", "LION 3"),
    ("lionmask1", "舞狮车 PRO", "LIONMASK 1"),
    ("lodi1", "经典敞篷跑车", "LODI 1"),
    ("lodi2", "野马敞篷跑车", "LODI 2"),
    ("lodi3", "灵动敞篷跑车", "LODI 3"),
    ("lodi4", "猎豹敞篷跑车", "LODI 4"),
    ("lodi5", "月影敞篷跑车", "LODI 5"),
    ("lodi6_z7ventus", "魅影敞篷跑车", "LODI 6 Z 7VENTUS"),
    ("lovelove1", "LoveMe 摇篮车", "LOVELOVE 1"),
    ("lovelove10", "魔力花篮车 SR", "LOVELOVE 10"),
    ("lovelove11", "魔力花篮车 E2", "LOVELOVE 11"),
    ("lovelove12", "约会花篮车 PRO", "LOVELOVE 12"),
    ("lovelove2", "幸福雏菊车 PRO", "LOVELOVE 2"),
    ("lovelove3", "纯洁百合车 PRO", "LOVELOVE 3"),
    ("lovelove4", "热情玫瑰车 PRO", "LOVELOVE 4"),
    ("lovelove5", "思念波斯菊车 PRO", "LOVELOVE 5"),
    ("lovelove6", "求爱郁金香车 PRO", "LOVELOVE 6"),
    ("lovelove7", "忠诚向日葵车 PRO", "LOVELOVE 7"),
    ("lovelove8", "约会花篮车 R4", "LOVELOVE 8"),
    ("lovelove9", "魔力花篮车 R4", "LOVELOVE 9"),
    ("loveme_z7", "甜蜜情侣车 Z7", "LoveMe Z7"),
    ("magma1", "熔岩 Z7", "MAGMA 1"),
    ("marathon1", "马拉松 C1", "Marathon C1"),
    ("marathon2", "马拉松 E2", "Marathon E2"),
    ("marathon3", "马拉松 G3", "Marathon G3"),
    ("marathon4", "马拉松 R4", "Marathon R4"),
    ("marathon5", "马拉松 PRO", "Marathon PRO"),
    ("marathon6", "马拉松 SR", "Marathon SR"),
    ("marathon7", "马拉松 SR-T3", "Marathon SR-T3"),
    ("marathon8", "马拉松 R4-X", "MARATHON 8"),
    ("marathon9", "马拉松 PRO-X", "MARATHON 9"),
    ("master1", "威豪 SR", "MASTER 1"),
    ("master2", "威豪 PRO", "MASTER 2"),
    ("master3", "威豪 PRO-SE", "MASTER 3"),
    ("mcdonald1", "MCDonald SR", "MCDONALD 1"),
    ("megabox1", "放映机 PRO-SE", "MEGABOX 1"),
    ("megabox2", "放映机 PRO", "MEGABOX 2"),
    ("minicooper1", "MINI PRO", "MINI COOPER 1"),
    ("minicooper2", "MINI PRO-A", "MINI COOPER 2"),
    ("minicooper3", "MINI PRO-B", "MINI COOPER 3"),
    ("minicooper4", "MINI PRO-X", "MINI COOPER 4"),
    ("minicooper5", "MINI COOPER-SS", "MINI COOPER 5"),
    ("minicooper6", "MINI COOPER", "MINI COOPER 6"),
    ("minicooper7", "MINI COOPER-B", "MINI COOPER 7"),
    ("minicooper8", "MINI COOPER-X", "MINI COOPER 8"),
    ("monkey1", "猕猴 SR", "MONKEY 1"),
    ("monster1", "魔怪 PRO", "Monster PRO"),
    ("monster2", "魔怪 PRO-W型", "MONSTER 2"),
    ("monster3", "魔怪 PRO-XE", "MONSTER 3"),
    ("monster4", "魔怪 PRO-Z", "MONSTER 4"),
    ("monster5", "魔怪 SR", "Monster SR"),
    ("monster6", "魔怪 SR-W", "Monster SR-W"),
    ("nighteagle1", "夜精灵 SR", "Night Eagle SR"),
    ("nighteagle2", "夜精灵SR魅影版", "NIGHT EAGLE 2"),
    ("nordic1", "飞碟车 R4", "NORDIC 1"),
    ("nymphwing1", "精灵之翼", "NYMPHWING 1"),
    ("octopus1", "章鱼车 E2", "OCTOPUS 1"),
    ("octopus2", "章鱼车 PRO", "OCTOPUS 2"),
    ("octopus3", "章鱼王 SR", "OCTOPUS 3"),
    ("owl", "猫头鹰 SR", "OWL"),
    ("owl2", "猫头鹰车 PRO", "OWL 2"),
    ("panda1", "熊猫 G3", "Panda G3"),
    ("panda2", "熊猫 PRO", "Panda PRO"),
    ("panda3", "机械熊猫 PRO", "Mecha Panda PRO"),
    ("panda4", "熊猫 SR", "Panda SR"),
    ("panda5", "烈焰熊猫 SR", "Flame Panda SR"),
    ("paragon1", "游侠 SR", "Paragon SR"),
    ("paragon2", "游侠 SR XE", "Paragon SR XE"),
    ("paragon3", "游侠 Z7 XE", "Paragon Z7 XE"),
    ("pasan1", "跑跑卡丁车 PRO", "PASAN 1"),
    ("pccafe1", "宝宝专用车 PRO", "PCCAFE 1"),
    ("pccafe10", "黑妞 5.5", "PCCAFE 10"),
    ("pccafe11", "蓝蓝 5.5", "PCCAFE 11"),
    ("pccafe12", "小强 5.5", "PCCAFE 12"),
    ("pccafe13", "宝宝 5.5", "PCCAFE 13"),
    ("pccafe14", "葱头 5.5", "PCCAFE 14"),
    ("pccafe15", "小乖 5.5", "PCCAFE 15"),
    ("pccafe16", "胖墩 5.5", "PCCAFE 16"),
    ("pccafe17", "奇奇 5.5", "PCCAFE 17"),
    ("pccafe18", "皮蛋 SR", "PCCAFE 18"),
    ("pccafe19", "黑妞 SR", "PCCAFE 19"),
    ("pccafe2", "皮蛋专用车 PRO", "PCCAFE 2"),
    ("pccafe20", "蓝蓝 SR", "PCCAFE 20"),
    ("pccafe21", "小强 SR", "PCCAFE 21"),
    ("pccafe22", "宝宝 SR", "PCCAFE 22"),
    ("pccafe23", "葱头 SR", "PCCAFE 23"),
    ("pccafe24", "小乖 SR", "PCCAFE 24"),
    ("pccafe25", "胖墩 SR", "PCCAFE 25"),
    ("pccafe26", "奇奇 SR", "PCCAFE 26"),
    ("pccafe3", "黑妞专用车 PRO", "PCCAFE 3"),
    ("pccafe4", "艾尔迪", "PCCAFE 4"),
    ("pccafe5", "胖墩专用车 PRO", "PCCAFE 5"),
    ("pccafe6", "蓝蓝卡丁车", "PCCAFE 6"),
    ("pccafe7", "小强卡丁车", "PCCAFE 7"),
    ("pccafe8", "小乖专用车 PRO", "PCCAFE 8"),
    ("pccafe9", "皮蛋 5.5", "PCCAFE 9"),
    ("peuzeot207cc", "标致敞篷 207", "PEUZEOT 207CC"),
    ("peuzeot207cc2", "标致敞篷 R4", "PEUZEOT 207CC 2"),
    ("peuzeot407", "标致敞篷 407", "PEUZEOT 407"),
    ("phoenix1", "凤凰车 PRO", "PHOENIX 1"),
    ("pig1", "福猪迎祥车 R4", "PIG 1"),
    ("pig2", "金猪祈福车 R4", "PIG 2"),
    ("pig3", "福猪迎祥车 SR", "PIG 3"),
    ("pig4", "金猪祈福车 SR", "PIG 4"),
    ("pig5", "金猪祈福车 PRO", "PIG 5"),
    ("pig6", "金猪鸿运车SR", "PIG 6"),
    ("plasma1", "等离子 FT", "Plasma FT"),
    ("plasma2", "等离子 PT", "Plasma PT"),
    ("plasma3", "等离子 FXT", "Plasma FXT"),
    ("plasma4", "等离子 PXT", "Plasma PXT"),
    ("plasma5", "等离子 SR", "Plasma SR"),
    ("plasma6", "等离子 SR-T", "Plasma SR-T"),
    ("plasma7", "等离子 EXT", "Plasma EXT"),
    ("plasma8", "等离子 EXT-W型", "PLASMA 8"),
    ("plasma_exv", "等离子 K7", "Plasma K7"),
    ("pot1", "无敌马桶车 R4", "Super Toilet R4"),
    ("pot2", "无敌马桶车 PRO", "Super Toilet PRO"),
    ("practice0", "新手练习车", "Novice Practice Kart"),
    ("practice1", "初级练习车", "Rookie Practice Kart"),
    ("practice2", "L3 练习车", "L3 Practice Kart"),
    ("practice3", "L2 练习车", "L2 Practice Kart"),
    ("practice4", "L1 练习车", "L1 Practice Kart"),
    ("practice5", "PRO 练习车", "PRO Practice Kart"),
    ("practiceblack0", "黑条纹练习车 · 新手", "Black-Stripe Practice · Novice"),
    ("practiceblack1", "黑条纹练习车 · 初级", "Black-Stripe Practice · Rookie"),
    ("practiceblack2", "黑条纹练习车 · L3", "Black-Stripe Practice · L3"),
    ("practiceblack3", "黑条纹练习车 · L2", "Black-Stripe Practice · L2"),
    ("practiceblack4", "黑条纹练习车 · L1", "Black-Stripe Practice · L1"),
    ("practiceblack5", "黑条纹练习车 · PRO", "Black-Stripe Practice · PRO"),
    ("practicer4", "黑条纹卡丁车 R4", "PRACTICE R 4"),
    ("prison1", "皮蛋追击者", "PRISON 1"),
    ("prison2", "宝宝追击者", "PRISON 2"),
    ("protosix1", "六代概念车", "Proto Six PRO"),
    ("protosix2", "概念车 SR", "Proto Six SR"),
    ("protosix3", "概念车 SRX", "Proto Six SRX"),
    ("pumpkin", "南瓜车", "PUMPKIN"),
    ("purifier1", "净化器", "PURIFIER 1"),
    ("quantum1", "量子火", "QUANTUM 1"),
    ("quantum2", "威猛 SR", "QUANTUM 2"),
    ("rabbit1", "兔兔车", "RABBIT 1"),
    ("rabbit2", "玉兔 SR", "RABBIT 2"),
    ("rabbit3", "玉兔 R4", "RABBIT 3"),
    ("rabbit4", "飞行兔 Z7", "RABBIT 4"),
    ("rabbit5", "黄金兔 SR", "RABBIT 5"),
    ("redfoot_z7", "Redfoot Z7", "REDFOOT Z 7"),
    ("rudolf1", "圣诞车", "RUDOLF 1"),
    ("rudolf2", "圣诞车 R4", "RUDOLF 2"),
    ("rudolf3", "红鼻驯鹿车 R4", "RUDOLF 3"),
    ("rudolf4", "红鼻驯鹿车 SR", "RUDOLF 4"),
    ("rudolf5", "红鼻驯鹿车 PRO", "RUDOLF 5"),
    ("rudolf6", "驯鹿车SR冰晶版", "RUDOLF 6"),
    ("rudolf7", "冰点驯鹿车 PRO", "RUDOLF 7"),
    ("rudolf8", "红鼻驯鹿车 E2", "RUDOLF 8"),
    ("saber1", "尖锋 C1", "Saber C1"),
    ("saber10", "尖锋 6.5", "Saber 6.5"),
    ("saber11", "尖锋 SR-光", "Saber SR Light"),
    ("saber2", "尖锋 E2", "Saber E2"),
    ("saber3", "尖锋 G3", "Saber G3"),
    ("saber4", "尖锋 R4", "Saber R4"),
    ("saber5", "尖锋 PRO", "Saber PRO"),
    ("saber6", "尖锋 SR", "Saber SR"),
    ("saber7", "尖锋 PRO-G型", "Saber PRO-G"),
    ("saber8", "尖锋 SR 地狱火", "Saber SR Hellfire"),
    ("saber9", "尖锋 Z7", "Saber Z7"),
    ("saber_z7gt", "尖锋 Z7-GT", "Saber Z7-GT"),
    ("school1", "校车", "SCHOOL 1"),
    ("school2", "校车 R4", "SCHOOL 2"),
    ("school3", "校车PRO特制版", "SCHOOL 3"),
    ("school4", "校车 PRO 豪华版", "SCHOOL 4"),
    ("school5", "校车 SR", "SCHOOL 5"),
    ("scooter", "小绵羊 PRO", "SCOOTER"),
    ("scooter2", "踏板车 R4", "SCOOTER 2"),
    ("sheffer1", "刀锋 SR", "Sheffer SR"),
    ("sheffer2", "刀锋 SR LE", "SHEFFER 2"),
    ("shoe1", "跑鞋车 SR", "SHOE 1"),
    ("shoe2", "跑鞋车 PRO", "SHOE 2"),
    ("shoe3", "蓝色跑鞋车 PRO", "SHOE 3"),
    ("shoe4", "跑鞋车 G3", "SHOE 4"),
    ("shoe5", "魔鞋 SR", "SHOE 5"),
    ("skuna1", "纵帆海盗船", "SKUNA 1"),
    ("skuna7", "海盗船 Z7", "Skuna Z7"),
    ("skuna7_n", "海盗船 Z7-N", "SKUNA 7 N"),
    ("skuna7_pc", "海盗船 Z7(网吧)", "SKUNA 7 PC"),
    ("skuna7gt", "黄金海盗船 Z7", "Gold Skuna Z7"),
    ("slrpro1", "黑骑士 PRO", "Black Knight PRO"),
    ("slrpro2", "黑骑士 SR", "Black Knight SR"),
    ("snowmobile1", "极地雪橇车 PRO", "SNOW MOBILE 1"),
    ("snowmobile2", "极地雪橇车 SR", "SNOW MOBILE 2"),
    ("snowmobile3", "极地雪橇车 SE", "SNOW MOBILE 3"),
    ("solid1", "合金 C1", "Solid C1"),
    ("solid2", "合金 E2", "Solid E2"),
    ("solid3", "合金 G3", "Solid G3"),
    ("solid4", "合金 R4", "Solid R4"),
    ("solid4le", "合金 R4-LE", "SOLID 4LE"),
    ("solid5", "合金 PRO", "Solid PRO"),
    ("solid5_2", "合金 PRO", "SOLID 5 2"),
    ("solid5_2le", "合金PRO限定版", "SOLID 5 2LE"),
    ("solid6", "合金 SR", "Solid SR"),
    ("solid7", "宝岛 G3", "SOLID 7"),
    ("solid8", "星级合金 SR", "SOLID 8"),
    ("solid9", "宝岛 SR", "SOLID 9"),
    ("solid_z7", "合金 Z7", "Solid Z7"),
    ("spider1", "蜘蛛 SR", "SPIDER 1"),
    ("spike7", "毒刺 Z7", "Spike Z7"),
    ("spike7_gt", "毒刺 Z7-GT", "Spike Z7-GT"),
    ("sprint", "幻影 SR", "Sprint SR"),
    ("sprinter_z7", "幻影 Z7", "Sprinter Z7"),
    ("storm1", "威龙 SR", "Storm SR"),
    ("storm2", "威龙 SR SE", "Storm SR SE"),
    ("storm_z7", "威龙 Z7", "Storm Z7"),
    ("storm_z7gt", "威龙 Z7 GT", "Storm Z7 GT"),
    ("storm_z7n", "威龙 Z7-N", "Storm Z7-N"),
    ("superjuniort1", "超级少年商务车", "SUPER JUNIOR T 1"),
    ("swat", "特勤战车 SR", "SWAT"),
    ("swat2", "特勤战车 Z7", "SWAT 2"),
    ("sweepi1", "梦幻 SR", "SWEEPI 1"),
    ("sweepi2", "梦幻 SR 圣诞版", "SWEEPI 2"),
    ("turtle1", "龟龟车 E2", "TURTLE 1"),
    ("turtle2", "特级龟龟", "TURTLE 2"),
    ("turtle3", "龟龟车 PRO", "TURTLE 3"),
    ("turtle4", "龟龟车 SR", "TURTLE 4"),
    ("venger", "冲锋战士 SR", "VENGER"),
    ("venger2", "冲锋战士SR勇士版", "VENGER 2"),
    ("vise1", "疾风 R4", "VISE 1"),
    ("vise2", "疾风 PRO", "VISE 2"),
    ("vise3", "疾风 SR", "VISE 3"),
    ("volt", "博特 Z7", "VOLT"),
    ("whiteangel", "蔷薇骑士 Z7", "White Angel Z7"),
    ("zenith1", "疾影 SR", "ZENITH 1"),
    ("zeno1", "飓风 SR", "Hurricane SR"),
];

#[inline]
pub fn lookup_kart_name_by_id(kart_id: i16, zh: bool) -> Option<&'static str> {
    KART_NAMES_BY_ID
        .binary_search_by_key(&kart_id, |&(id, _, _)| id)
        .ok()
        .map(|idx| if zh { KART_NAMES_BY_ID[idx].1 } else { KART_NAMES_BY_ID[idx].2 })
}

#[inline]
pub fn lookup_kart_name_by_folder(folder: &str, zh: bool) -> Option<&'static str> {
    let low = folder.to_ascii_lowercase();
    KART_NAMES_BY_FOLDER
        .binary_search_by_key(&low.as_str(), |&(f, _, _)| f)
        .ok()
        .map(|idx| if zh { KART_NAMES_BY_FOLDER[idx].1 } else { KART_NAMES_BY_FOLDER[idx].2 })
}

/// Returns `true` when `token` appears in uppercase ASCII/UTF-8 `text` as a standalone
/// engine-generation marker (e.g. `"SR"`, `"Z7"`, `"PRO"`, `"R4"`, `"G3"`, `"E2"`, `"C1"`, `"HT"`)
/// rather than embedded inside an unrelated English word (`"PROTO"`, `"SPRINT"`, `"KNIGHT"`).
fn has_gen_token(text: &str, token: &str, allow_variant_suffix: bool) -> bool {
    let up = text.to_ascii_uppercase();
    let bytes = up.as_bytes();
    let tbytes = token.as_bytes();
    let tlen = tbytes.len();
    if tlen == 0 || bytes.len() < tlen {
        return false;
    }
    let mut start = 0usize;
    while let Some(rel) = up[start..].find(token) {
        let pos = start + rel;
        let before_ok = pos == 0 || !bytes[pos - 1].is_ascii_alphanumeric();
        let after_pos = pos + tlen;
        let after_ok = if after_pos >= bytes.len() {
            true
        } else {
            let next = bytes[after_pos];
            if !next.is_ascii_alphanumeric() {
                true
            } else if allow_variant_suffix {
                let tail = &up[after_pos..];
                // Recognize standard KartRider variant suffixes glued directly onto engine names:
                // e.g. `SRX-9`, `Z7GT`, `Z7N`, `Z7E`, `PRO-G`, `SRSE`, `SRLE`, `SRXE`, `SRPC`.
                let multi = ["GT", "SE", "LE", "XE", "X9", "PC"];
                let multi_ok = multi.iter().any(|suf| {
                    tail.starts_with(suf)
                        && tail
                            .as_bytes()
                            .get(suf.len())
                            .is_none_or(|b| !b.is_ascii_alphanumeric())
                });
                let single_ok = matches!(next, b'X' | b'N' | b'W' | b'E' | b'B' | b'S' | b'Z' | b'T' | b'A')
                    && tail
                        .as_bytes()
                        .get(1)
                        .is_none_or(|b| !b.is_ascii_alphanumeric());
                multi_ok || single_ok
            } else {
                false
            }
        };
        if before_ok && after_ok {
            return true;
        }
        start = pos + 1;
    }
    false
}

fn detect_engine_gen_from_text(text: &str) -> Option<u8> {
    // Check highest-to-lowest generation tokens so e.g. "Z7" beats any earlier token.
    const TOKENS: &[(u8, &str, bool)] = &[
        (12, "V1", false),
        (11, "X", false),
        (9, "NEW", false),
        (8, "HT", false),
        (7, "Z7", true),
        (6, "SR", true),
        (5, "PRO", true),
        (4, "R4", true),
        (3, "G3", true),
        (2, "E2", true),
        (1, "C1", true),
    ];
    for &(engine_gen, tok, allow_suf) in TOKENS {
        // Avoid false positives on single-letter "X" suffixes like "CokePlay PRO-X" / "MINI PRO-X"
        if tok == "X" {
            continue;
        }
        if has_gen_token(text, tok, allow_suf) {
            return Some(engine_gen);
        }
    }
    None
}

/// Resolves a kart's canonical KartRider engine generation number:
/// `1=C1`, `2=E2`, `3=G3`, `4=R4`, `5=PRO`, `6=SR`, `7=Z7`, `8=HT`, `9=NEW`, `10=9`, `11=X`, `12=V1`
/// (and `0` for unclassified special karts like `dummyBox`).
///
/// Official PopKart CN/EN display name generation markers take precedence over raw `itemTable.xml`
/// `grade` values to correct the ~21 Nexon XML typos (e.g. `超级南瓜车 Z7`, `黄金捍卫者SR`, `魔力花篮车 E2`).
pub fn kart_engine_gen(kart_id: i16, folder: &str, xml_grade: u8) -> u8 {
    if let Some(cn) = lookup_kart_name_by_id(kart_id, true) {
        if let Some(g) = detect_engine_gen_from_text(cn) {
            return g;
        }
    }
    if let Some(en) = lookup_kart_name_by_id(kart_id, false) {
        if let Some(g) = detect_engine_gen_from_text(en) {
            return g;
        }
    }
    if xml_grade > 0 {
        return xml_grade;
    }
    if let Some(g) = detect_engine_gen_from_text(folder) {
        return g;
    }
    0
}

/// Chronological sort key for engine generations (`C1=1 < E2=2 < G3=3 < R4=4 < PRO=5 < SR=6 < Z7=7 < HT=8 < ...`),
/// placing unclassified special karts (`engine_gen == 0`) cleanly at the very end (`u8::MAX`).
#[inline]
pub fn kart_engine_gen_sort_key(engine_gen: u8) -> u8 {
    if engine_gen == 0 {
        u8::MAX
    } else {
        engine_gen
    }
}

/// Short display badge label for a kart engine generation.
#[inline]
pub fn kart_engine_gen_label(engine_gen: u8) -> &'static str {
    match engine_gen {
        1 => "C1",
        2 => "E2",
        3 => "G3",
        4 => "R4",
        5 => "PRO",
        6 => "SR",
        7 => "Z7",
        8 => "HT",
        9 => "NEW",
        10 => "9",
        11 => "X",
        12 => "V1",
        _ => "SP",
    }
}

/// Distinct visual pill color per engine generation (desaturated cool slate when unowned).
#[inline]
pub fn kart_engine_gen_badge_color(engine_gen: u8, owned: bool) -> [f32; 4] {
    if !owned {
        return [0.34, 0.39, 0.46, 0.90];
    }
    match engine_gen {
        1 => [0.40, 0.50, 0.62, 0.94], // C1: steel slate
        2 => [0.14, 0.60, 0.46, 0.94], // E2: emerald teal
        3 => [0.16, 0.48, 0.86, 0.95], // G3: cobalt blue
        4 => [0.48, 0.30, 0.86, 0.95], // R4: royal violet
        5 => [0.88, 0.46, 0.10, 0.96], // PRO: fiery orange
        6 => [0.84, 0.16, 0.40, 0.96], // SR: crimson magenta
        7 => [0.86, 0.62, 0.06, 0.98], // Z7: radiant gold
        8..=12 => [0.08, 0.68, 0.88, 0.98], // HT / NEW / 9 / X / V1: diamond cyan
        _ => [0.36, 0.44, 0.56, 0.92],
    }
}
