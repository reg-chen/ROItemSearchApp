-- 手動對照 TWRO 物品說明、裝備與套裝、常駐技能及 USER_AttackTriggers。僅列限時差額。
-- Bindings 以穩定 Buff ID 連結 Skill Code，不以同名技能或職業前綴猜測。
-- 左側為穩定 Buff ID（註解為顯示名稱）；右側代碼對應 skillneme.csv 及職業技能樹。
-- 同一技能已有勾選框時，在下方 Triggers 補上裝備效果即可，不必再新增一份技能資料。
Bindings = {
    ["custom:30e490f107c251859a97a9502c6f79d0"] = {"SM_MAGNUM"}, -- 怒爆
    ["custom:e5c6fd1faa4554828bc3106eea0ebd8d"] = {"DK_DRAGONIC_AURA"}, -- 天龍光環
    ["custom:5df63868b79354d1b8492604e71dc2ee"] = {"LK_CONCENTRATION"}, -- 集中攻擊
    ["custom:350e572439525c429a619e404472a6bc"] = {"LK_AURABLADE"}, -- 靈氣劍
    ["custom:b0b145b27edd518e92de24b61b9d5616"] = {"LG_SHIELDSPELL"}, -- 盾咒LV3
    ["custom:4d86321fd4325c2487113336fd5419c7"] = {"LG_INSPIRATION"}, -- 靈感
    ["custom:d1506db34e895ddaa9973686d732adac"] = {"IG_HOLY_SHIELD"}, -- 抗性聖盾
    ["custom:15b133d1ebda5004bb63fbfc8792166b"] = {"IG_GRAND_JUDGEMENT"}, -- 末日審判
    ["custom:b5b30962a3975115b1c328b9c6fb0501"] = {"IG_ATTACK_STANCE"}, -- 攻擊架式
    ["custom:7ddae784af3c5775b53edaee370ce41e"] = {"IG_GUARD_STANCE"}, -- 防禦架式
    ["custom:cf470707824b5d3a9f72f7f3b66569b3"] = {"PR_IMPOSITIO"}, -- 神威祈福
    ["custom:b7feb9c47b245e509323507a1512781c"] = {"AB_CLEMENTIA"}, -- 慈悲術
    ["custom:30504f138fd8504c8347b4b5429831bc"] = {"AL_BLESSING"}, -- 天使之賜福
    ["custom:6f0fd10149f85ecea14d6bde51a81920"] = {"AB_CANTO"}, -- 純白百合花
    ["custom:da0fb2bc26a95c73a7b4262b5c4cc21a"] = {"AL_INCAGI"}, -- 加速術
    ["custom:38d88c3bcdae5054b14eb3c590710d5b"] = {"AL_ANGELUS"}, -- 天使之障壁
    ["custom:73cdfec3d7cb527784fa0a948c0c30b5"] = {"CD_COMPETENTIA"}, -- 神聖權能
    ["custom:51ea2532f95c57fdaa83b6d11f8f5b03"] = {"CD_RELIGIO"}, -- 全心奉獻
    ["custom:d6fb5252c4b6579d94a2773edcd9b3e0"] = {"CD_BENEDICTUM"}, -- 祝福讚歌
    ["custom:fcbdeb73066f5ddb9b35d4f53113f692"] = {"CD_ARGUTUS_TELUM"}, -- 神聖防護
    ["custom:43172b7ec25a5983921ac414daf5ff34"] = {"CD_ARGUTUS_VITA"}, -- 光耀天命
    ["custom:7748a538053a563082ada2ca8df0903a"] = {"CD_PRESENS_ACIES"}, -- 爆裂聖光
    ["custom:dee0d6ee52615832b8ab0201640b1ca7"] = {"AB_EXPIATIO"}, -- 贖罪
    ["custom:819924485b87500ba28a31b392fbf2b8"] = {"SR_GENTLETOUCH_ENERGYGAIN"}, -- 點穴-球
    ["custom:b967196f8abd514b8a70fd514b91b7cc"] = {"SR_GENTLETOUCH_CHANGE"}, -- 點穴-反
    ["custom:e5e25d3e259a507baaf41c6d95a5adfc"] = {"SR_GENTLETOUCH_REVITALIZE"}, -- 點穴-活
    ["custom:5a8126b49efe5fe38d0419d7972f3abe"] = {"IQ_POWERFUL_FAITH"}, -- 堅毅信念
    ["custom:752cdddc54bb5fbda3b47fa1a3f6e467"] = {"IQ_FIRM_FAITH"}, -- 堅定信念
    ["custom:9db85d605c605bee934acc30b8ffb54d"] = {"IQ_SINCERE_FAITH"}, -- 真誠信念
    ["custom:74a307a43695520481f2794bb15837a0"] = {"IQ_MASSIVE_F_BLASTER"}, -- 焰魔散彈
    ["custom:57c172752ab553ddb8fa0667f948052e"] = {"ASC_EDP"}, -- 致命塗毒
    ["custom:6fb5d804909d50afa62a51c9e6eba302"] = {"SHC_POTENT_VENOM"}, -- 強效毒液
    ["custom:3c3e9183d79f5dd9a55fdd3273fa79c7"] = {"SHC_SHADOW_EXCEED"}, -- 魅影強化
    ["custom:574c5d05ba3052ddaf191c0d8a630c2b"] = {"GC_CLOAKINGEXCEED"}, -- 偽裝強化
    ["custom:62bdc0b5f06256ceb4c4a4a643910324"] = {"GC_POISONINGWEAPON"}, -- 劇毒武器
    ["custom:0419aa9fb0065e1f8c9fc74fe2c7579e"] = {"GC_POISONINGWEAPON"}, -- 劇毒武器:熱病
    ["custom:d071b133e2cd58de82a79d4980d0136e"] = {"GC_POISONINGWEAPON"}, -- 劇毒武器:狂笑
    ["custom:99068ccd83e65732b26e11f5d9a71e25"] = {"SOA_TALISMAN_OF_FIVE_ELEMENTS"}, -- 五行符
    ["custom:e4d09d3ed3e551f1862b6e53682ceaaf"] = {"SOA_TALISMAN_OF_WARRIOR"}, -- 武士符
    ["custom:308c564af8cf52aeb1afc3cfac7dbfab"] = {"SP_SOULFALCON"}, -- 隼鷹靈魂
    ["custom:40b387a72efc5ad39cd05b04f2e9b177"] = {"SOA_TALISMAN_OF_MAGICIAN"}, -- 法師符
    ["custom:e137b6eee1215a8a9dac68fb0676fb0f"] = {"SP_SOULFAIRY"}, -- 精靈靈魂
    ["custom:45a8c9d5c2b55c16a461b4febc39082a"] = {"SOA_SOUL_OF_HEAVEN_AND_EARTH"}, -- 天地神靈
    ["custom:d8cbe790572958e5ae3e7e28f0f96b12"] = {"SOA_CIRCLE_OF_DIRECTIONS_AND_ELEMENTALS"}, -- 四方五行的保佑
    ["custom:3d126485aefb507e9253259c5b4d93aa"] = {"AC_CONCENTRATION"}, -- 心神凝聚
    ["custom:9ff9ef79576e5e1c8b6341179213f4bf"] = {"SN_SIGHT"}, -- 狙殺瞄準
    ["custom:b1204ba8f7695c43ab7204979ed3714d"] = {"RA_UNLIMIT"}, -- 精英狙擊
    ["custom:2eb5241f410051a29125459f54c0b012"] = {"WH_CALAMITYGALE"}, -- 憤怒暴風
    ["custom:9cf41b9e48a05c7885421af942507313"] = {"BA_POEMBRAGI"}, -- 布萊奇之詩
    ["custom:17ad224df3845be68cd074954e21d101"] = {"MI_RUSH_WINDMILL"}, -- 朝風車突擊
    ["custom:e0de86e991465f3faee0d754fa9d17a8"] = {"BA_APPLEIDUN"}, -- 伊登的蘋果
    ["custom:fde8620524d75c099e8517984996e198"] = {"DC_FORTUNEKISS"}, -- 女神之吻
    ["custom:9dde22557636520dbd036d3545f1a336"] = {"WA_MOONLIT_SERENADE"}, -- 月光小夜曲
    ["custom:d7bdadea61ed559f95690267943bad33"] = {"WA_SWING_DANCE"}, -- 搖擺舞
    ["custom:4315dc4cd98d5dd1b01b479c15edc6c1"] = {"TR_MYSTIC_SYMPHONY"}, -- 神秘交響曲
    ["custom:bb99a96016605ccf9e97e96cc4d58008"] = {"BD_DRUMBATTLEFIELD"}, -- 戰鼓震天
    ["custom:fc6b566959e65a94a47d1a77a58e316b"] = {"WM_FRIGG_SONG"}, -- 豐年頌
    ["custom:04d765d46bb35e73b0370770c508c8fe"] = {"WM_LERADS_DEW"}, -- 雷拉多露水
    ["custom:eea85ce6af285e83a44eb6a450d1c061"] = {"WM_UNLIMITED_HUMMING_VOICE"}, -- 無限哼唱聲
    ["custom:839cb4b8c6485e84932945ce7f9d73f9"] = {"WM_DANCE_WITH_WUG"}, -- 與狼共舞
    ["custom:047ebdedf1675b13a8d2bd680998e203"] = {"TR_PRON_MARCH"}, -- 普隆德拉進行曲
    ["custom:b14e21b2874c51a183ae06181da59224"] = {"TR_JAWAII_SERENADE"}, -- 暮色小夜曲
    ["custom:8a0a0ae69994533390c02a4af8d2ad31"] = {"ABC_UNLUCKY_RUSH", "ABC_CHASING_BREAK", "ABC_CHASING_SHOT", "ABC_CHAIN_REACTION_SHOT"}, -- 追跡狀態
    ["custom:b8cc96b710635672ac9d5d19d790dd75"] = {"ABC_ABYSS_SQUARE"}, -- 靠近狀態
    ["custom:8ecffd409d6550e9b44e16e4f2cd0c28"] = {"ABC_ABYSS_SLAYER"}, -- 深淵殺手
    ["custom:dde1e6bb18045cd59e33e4f84de97ce3"] = {"SC_AUTOSHADOWSPELL"}, -- 自動魅影念咒
    ["custom:7f5bdcc96b31590db0a35eeaf348c43d"] = {"SO_SPELLFIST"}, -- 魔力拳
    ["custom:a77d27d4926d5e16ab1d337af8e46ed6"] = {"SO_EL_CONTROL"}, -- 精靈控制Lv.1
    ["custom:a9d167a574c65c6a865b9940a8e8f716"] = {"EM_SUMMON_ELEMENTAL_ARDOR"}, -- 召喚元素:阿爾多雷 火
    ["custom:c5c6ac1d729351b59ca3b7d8e1a788fa"] = {"EM_SUMMON_ELEMENTAL_DILUVIO"}, -- 召喚元素:迪盧比奧 水
    ["custom:73d8a4753b8f5be3be5e66e8a89bb9b9"] = {"EM_SUMMON_ELEMENTAL_PROCELLA"}, -- 召喚元素:普羅賽拉 風
    ["custom:4adf36e896ee56eb8be8ae99e0d7a9ed"] = {"EM_SUMMON_ELEMENTAL_TERREMOTUS"}, -- 召喚元素:泰雷莫圖斯 地
    ["custom:a98077ce97a0511fb2e39072a18ba630"] = {"EM_SUMMON_ELEMENTAL_SERPENS"}, -- 召喚元素:普羅賽拉 毒
    ["custom:d9d9c026e2265a5dad3c1373979d32c9"] = {"SA_VOLCANO"}, -- 火屬性領域
    ["custom:166a7af7b3175f208edbb8da225154f3"] = {"SA_DELUGE"}, -- 水屬性領域
    ["custom:1868fd80b2f25492a14b8f401092e37b"] = {"SA_VIOLENTGALE"}, -- 風屬性領域
    ["custom:4530cf5b1d525be09c55fd64d523a20f"] = {"SO_FIRE_INSIGNIA"}, -- 火之紋章LV3
    ["custom:4b39c08bf33d51919c0bfe9c8698bbad"] = {"SO_WIND_INSIGNIA"}, -- 風之紋章LV3
    ["custom:58fb0abc3dcd5e36b28e40941c294b35"] = {"SO_WATER_INSIGNIA"}, -- 水之紋章LV3
    ["custom:b95b037814e5531397b242cccaf82beb"] = {"SO_EARTH_INSIGNIA"}, -- 地之紋章LV3
    ["custom:c6ea6fdb54fe584aa4d2f7c31206db97"] = {"EM_SPELL_ENCHANTING"}, -- 咒力賦予
    ["custom:20764d3637025444af89ce85eeff2b28"] = {"SO_STRIKING"}, -- 打擊強化
    ["custom:d4fcac75f82b5529aded2c81e3638200"] = {"MC_LOUD"}, -- 大聲吶喊
    ["custom:dc92ed715faf55038eac1356345b816c"] = {"GN_CARTBOOST"}, -- 手推車加速（基因）
    ["custom:fcaaf51ed11257cdbc417e75d2a50695"] = {"WS_CARTBOOST"}, -- 手推車加速（鐵匠）
    ["custom:3055d07ebba8513eadad57eb34a42b63"] = {"MG_ENERGYCOAT"}, -- 能量外套
    ["custom:3aa289aaf7a051bcb9a10d0d22fb1002"] = {"BO_RESEARCHREPORT"}, -- 研究報告
    ["custom:c721be734583540fbae81baa99a97be2"] = {"BS_OVERTHRUST"}, -- 凶砍
    ["custom:7caa58764eba5d03a9287e41c64a8cc9"] = {"BS_OVERTHRUST"}, -- 凶砍(隊友)
    ["custom:27067cf800235a4490fc7f829ec3052f"] = {"WS_OVERTHRUSTMAX"}, -- 凶砍最大值
    ["custom:c4ace3437eb7526a9faf0fae7b4bac54"] = {"BS_ADRENALINE"}, -- 速度激發
    ["custom:515de31ed3e65daba475e8bfa5d795a5"] = {"BS_WEAPONPERFECT"}, -- 無視體型攻擊
    ["custom:a754ffd78b155e0195dd0e08016766c4"] = {"BS_MAXIMIZE"}, -- 武器值最大化
    ["custom:977d9b922cc95ea88911f13c702d3060"] = {"MT_AXE_STOMP"}, -- 戰斧踏滅狀態
    ["custom:5ff8f83762f45912b5845c9d13c79132"] = {"NC_MADOLICENCE"}, -- 騎乘魔導機甲
    ["custom:230d38135220556f8c921211fd35edb2"] = {"WL_TELEKINESIS_INTENSE"}, -- 終極念力
    ["custom:47c7129db66b5acbaa967e4127fafe87"] = {"HW_MAGICPOWER"}, -- 魔力增幅
    ["custom:c3b1692e32ad55c69b11550603bfab17"] = {"AG_CLIMAX"}, -- 魔力巔峰Lv1(水晶波爆)
    ["custom:84177c51e0b2573d917b489bd83ca1fe"] = {"AG_CLIMAX"}, -- 魔力巔峰Lv3
    ["custom:69306e32caf65ae58fc17bcd84352379"] = {"AG_CLIMAX"}, -- 魔力巔峰Lv4(毀滅颶風)
    ["custom:15414a5970ce582d87b4b9b47e6b3e4e"] = {"WL_RECOGNIZEDSPELL"}, -- 魔法省悟
    ["custom:729685a79bcf502e9940a551fd792a3a"] = {"HN_BREAKINGLIMIT"}, -- 突破極限
    ["custom:838fb12fc2005ecfb5a399460445f3b6"] = {"HN_RULEBREAK"}, -- 突破規矩
    ["custom:1b2727bd4acd56f1aa98b157dbfa66b9"] = {"HN_OVERCOMING_CRISIS"}, -- 征服危機
    ["custom:7647e4ddaa0f5595b39d7ba3fb595e5c"] = {"NJ_NEN"}, -- 念
    ["custom:067b46481ac85b63a815b1d06035f6b7"] = {"KO_KAHU_ENTEN"}, -- 火符:炎天
    ["custom:60bd71b663135c94ac85354e0f0b4f2b"] = {"KO_HYOUHU_HUBUKI"}, -- 冰符:吹雪
    ["custom:46a55b3ed6f950c58a280d63e61cef54"] = {"KO_KAZEHU_SEIRAN"}, -- 風符:青嵐
    ["custom:c6df1d9f332e5ddb8f5f67fb23155fec"] = {"KO_DOHU_KOUKAI"}, -- 地符:剛塊
    ["custom:ca783a94ab8a546eb579dd7e19c80cbd"] = {"KO_IZAYOI"}, -- 十六夜
    ["custom:ae0edb111c375e84b317fb3ebf07faef"] = {"OB_ZANGETSU"}, -- 變形的上弦月
    ["custom:d705356a3bfc5bc8a55cab76a77cc9dc"] = {"KG_KAGEMUSYA"}, -- 影子武士
    ["custom:0696a5760f94585e839cf294b18fef89"] = {"SS_FOUR_CHARM"}, -- 四色符
    ["custom:19dd068cb6135bad8968a610360f7db6"] = {"KO_JYUMONJIKIRI"}, -- 十字創傷狀態
    ["custom:90fdd0dd60875237be0480509f60196c"] = {"SS_KAGEAKUMU", "SS_HITOUAKUMU", "SS_ANKOKURYUUAKUMU"}, -- 噩夢狀態
    ["custom:738c86954fa154219f4923a592c91ebe"] = {"SS_FUUMAKOUCHIKU"}, -- 暗器狀態
    ["custom:b5e4bccea97e5b3bae1a9f97beda6ecc"] = {"NW_HIDDEN_CARD"}, -- 王牌出手
    ["custom:92574accfa225fdaa94ba04267738015"] = {"NW_INTENSIVE_AIM"}, -- 專注瞄準
    ["custom:f45882d956dd5be88fdd77dc09e8ac90"] = {"GS_GATLINGFEVER"}, -- 格林狂熱
    ["custom:da8ef18961275e0191013ebdf4910774"] = {"GS_MADNESSCANCEL"}, -- 瘋狂凱斯樂
    ["custom:63c77ffbbd8350a9b8032aed9c350335"] = {"RL_P_ALTER"}, -- 白金祭壇
    ["custom:dcf5fe3fba2154af90980fde442a72f1"] = {"SU_BUNCHOFSHRIMP"}, -- 蝦群
    ["custom:b8cea874290d5405a3c90518b25616c0"] = {"SU_ARCLOUSEDASH"}, -- 捲甲蟲暴衝
    ["custom:87c88c6ad9aa554f88fd8ae7bd152ba9"] = {"SU_CHATTERING"}, -- 喵喵/喵喵不休
    ["custom:d5644ce3e0cf59a3998118ebc132e956"] = {"SH_TEMPORARY_COMMUNION"}, -- 急速交流
    ["custom:fe083b7b938a53169f1a153fcfd60a9c"] = {"SH_SANDY_FESTIVAL_OF_KI_SUL"}, -- 神龜沙雕節
    ["custom:c245395f60ce52a89a66daee787304bc"] = {"SH_MARINE_FESTIVAL_OF_KI_SUL"}, -- 神龜海洋慶典
    ["custom:e4020a05c16b500f9a7ac2031b94d059"] = {"SH_COLORS_OF_HYUN_ROK"}, -- 玄鹿五色角
    ["custom:30b485bbbc6b5de58495fc045949602b"] = {"SH_BLESSING_OF_MYSTICAL_CREATURES"}, -- 靈物祝福
    ["custom:ab28c2ddfb175a1aaadeea05e2c99895"] = {"TK_SEVENWIND"}, -- 溫暖的風
    ["custom:9e496838c4105f1eb1911984a9276690"] = {"SJ_SUNSTANCE"}, -- 太陽英姿
    ["custom:00a824664d2254a3b11265093927c482"] = {"SJ_LUNARSTANCE"}, -- 月亮英姿
    ["custom:460ee2b38b6153e382559b4b3cbb26f6"] = {"SJ_STARSTANCE"}, -- 星星英姿
    ["custom:828719e5b7c55714a603e0c803de9c7c"] = {"SJ_UNIVERSESTANCE"}, -- 宇宙英姿
    ["custom:8e163ac2f9e859278731d432e4cc39cc"] = {"SJ_LIGHTOFSUN"}, -- 太陽光輝
    ["custom:f8872a4fad4a5e2f946e296200dc7010"] = {"SJ_LIGHTOFMOON"}, -- 月亮光輝
    ["custom:71aadbeb8c3d5760b8ea1bb972f24afd"] = {"SJ_LIGHTOFSTAR"}, -- 星星光輝
    ["custom:69aed917fa385e039b8322e11292a55a"] = {"SKE_RISING_SUN"}, -- 天氣正午
    ["custom:8087d73540955b36a1d695721e6d60eb"] = {"SKE_RISING_MOON"}, -- 天氣午夜
    ["custom:bfbee9df30f15f3abb9c6d0bd9c629e0"] = {"SKE_RISING_SUN", "SKE_RISING_MOON"}, -- 天機合一
    ["custom:d00c1b6f15fd553fa9e4a546911aed12"] = {"SG_FUSION"}, -- 太陽和月亮和星星的融合
    ["custom:81b676e43bbf5ae8a1b0feeb7cd3193b"] = {"SG_HATE"}, -- 太陽和月亮和星星的奇蹟/憎惡
}

-- ===== 使用技能後的裝備效果 =====
-- 新增前先比對 EquipmentProperties.lua 的單件、套裝效果及 USER_AttackTriggers.lua 的攻擊觸發。
-- Effects 只填使用技能後額外增加的部分，沿用原有裝備效果指令。Description 與 FollowUp 用於顯示提示。
--
-- Item 為來源物品 ID，Skills 填觸發技能的英文代碼。Seconds 為持續秒數，供提示及效果來源顯示。
-- Refine 看來源物品的最低精煉值，Sum 看兩件精煉總和，Grade 為最低階級（4 代表 A 階）。
-- 指定 Partners 時，來源物品及選中的搭配物品都必須符合 Grade。
-- Jobs 限定職業，PureJob 比對職業系別，WeaponTypes 比對右手武器種類。
-- Learned 每組依序填技能 ID 及最低已學等級，多組時須全部符合。
-- 每筆規則只套用一次。Skills 任一可觸發，Requires 全部需要，Partners 擇一。
-- {weapon} 為搭配武器精煉，{refine} 為本件精煉，{above6} 為超過 +6 的精煉次數。
-- Chance = 0 代表未公告機率。勾選表示效果已觸發，不計算期望值。
Triggers = {
    -- 附魔與階級解鎖
    -- 超級初學者石(頭下)  iteminfo_new.lua L331233
    { Item = 312405, RuleId = "custom:26d5d54866c25b15b9e4bfe283929348", Skills = {"NV_HELPANGEL"}, Seconds = 300,
      Effects = {"AddSkillMDamage(10, 15)"},
      Description = "全屬性魔法傷害 +15%" },
    -- 上古白金盾-LT  iteminfo_new.lua L366249
    { Item = 460133, RuleId = "custom:30fd72b3231750cdb8b6acdbce6ff9fe", Skills = {"SA_MAGICROD"}, Seconds = 30, Grade = 4,
      Effects = {"Magicimmune(1)"},
      Description = "魔法免疫" },
    -- 超初與終初
    -- 邊界符文冠冕(終極初學者)  iteminfo_new.lua L401170
    { Item = 400991, RuleId = "custom:820e8a2311e85d0b8eb010131a131c35", Skills = {"HN_RULEBREAK"}, Seconds = 150, Partners = {550177}, Grade = 4, Sum = 24,
      Effects = {"AddDamage_SKID(1, 5227, 7 * {weapon})", "AddDamage_SKID(1, 5216, 7 * {weapon})"},
      FollowUp = "雷鳴術風暴追加龍捲風暴，新霜凍術追加冰晶飛瀑 Lv.5",
      Description = "武器每精煉 +1，龍捲風暴、冰晶飛瀑各 +7%" },
    -- 戰魂(超級初學者)Lv.2  iteminfo_new.lua L161188
    { Item = 300065, RuleId = "custom:3c6b06b72fe052c68b475ccc6eff80ef", Skills = {"GN_CARTBOOST"}, Seconds = 60, Requires = {400039},
      Effects = {"AddExtParam(1, 41, 30)"},
      Description = "額外 ATK +30" },
    -- 戰魂(超級初學者)Lv.3  iteminfo_new.lua L182659
    { Item = 300066, RuleId = "custom:6384d5bda771583cbb8488694394f75d", Skills = {"GN_CARTBOOST"}, Seconds = 120, Requires = {400039},
      Effects = {"AddExtParam(1, 41, 50)"},
      Description = "額外 ATK +50" },
    -- 指定技能增傷
    -- 旋律鋼琴之翼  iteminfo_new.lua L355333
    { Item = 480604, RuleId = "custom:5a3cac672c5f5243b2e93f894ad61cc3", Skills = {"BD_DRUMBATTLEFIELD"}, Seconds = 60, Refine = 13,
      Effects = {"AddExtParam(1, 242, 25)",
                 "AddExtParam(1, 243, 25)",
                 "AddDamage_SKID(1, 5356, 30)",
                 "AddDamage_SKID(1, 5353, 30)",
                 "AddDamage_SKID(1, 5354, 30)"},
      Description = "金屬狂怒、玫瑰箭矢各 +30%，P.ATK、S.MATK 各 +25" },
    -- 奧丁恩惠盾牌  iteminfo_new.lua L350284
    { Item = 460112, RuleId = "custom:cde1d435fa425f878dd79ffad7a05e9c", Skills = {"CR_GRANDCROSS"}, Seconds = 30, Refine = 13,
      Effects = {"AddDamage_SKID(1, 5267, 20)", "AddDamage_SKID(1, 2321, 35)"},
      Description = "聖十字雨 +20%、創世之光 +35%" },
    -- 奧丁恩惠盾牌-LT  iteminfo_new.lua L350310
    { Item = 460113, RuleId = "custom:d7b6bd6e392950128b52abbfc7fe4676", Skills = {"CR_GRANDCROSS"}, Seconds = 30, Refine = 13,
      Effects = {"AddDamage_SKID(1, 5267, 30)", "AddDamage_SKID(1, 2321, 50)"},
      Description = "聖十字雨 +30%、創世之光 +50%" },
    -- 無盡晶片-Max  iteminfo_new.lua L186460
    { Item = 490264, RuleId = "custom:d428f8da7ab05913a59b6eaad479d299", Skills = {"MT_D_MACHINE"}, Seconds = 120, Requires = {490218}, PureJob = 5,
      Effects = {"AddDamage_SKID(1, 2261, 30)", "AddDamage_SKID(1, 5295, 30)"},
      Description = "加農砲、戰斧踏滅各 +30%" },
    -- 無盡晶片-EX  iteminfo_new.lua L310456
    { Item = 490572, RuleId = "custom:5369998fc5815296bc72eb3f2a1346fc", Skills = {"MT_D_MACHINE"}, Seconds = 120, Requires = {490492}, PureJob = 5,
      Effects = {"AddDamage_SKID(1, 2261, 30)",
                 "AddDamage_SKID(1, 5295, 30)",
                 "AddDamage_SKID(1, 6002, 20)",
                 "AddDamage_SKID(1, 6004, 20)"},
      Description = "加農砲、戰斧踏滅各 +30%，閃光衝擊波、強力粉碎各 +20%" },
    -- 戰魂頭盔(拳皇)  iteminfo_new.lua L177688
    { Item = 400041, RuleId = "custom:4c7913a484e052f1b65cee813c485f02", Skills = {"SJ_PROMINENCEKICK"}, Seconds = 10, Refine = 11,
      Effects = {"AddDamage_SKID(1, 2592, 30)"},
      Description = "太陽爆炸 +30%" },
    -- 戰魂頭盔(獵靈士)  iteminfo_new.lua L181244
    { Item = 400042, RuleId = "custom:b8121c756ffb52d2845f4db4cba21ad0", Skills = {"SL_SMA"}, Seconds = 10, Refine = 11,
      Effects = {"AddDamage_SKID(1, 2602, 30)", "AddDamage_SKID(1, 2604, 30)"},
      Description = "艾斯帕、艾斯核各 +30%" },
    -- 羅斯特機關槍  iteminfo_new.lua L77371
    { Item = 830001, RuleId = "custom:5355771d9613586ba62fd9b2fff27190", Skills = {"RL_FIRE_RAIN"}, Seconds = 10, Refine = 11,
      Effects = {"AddDamage_SKID(1, 2565, 15)"},
      Description = "圓桌舞蹈 +15%" },
    -- 羅斯特榴彈槍  iteminfo_new.lua L132168
    { Item = 840000, RuleId = "custom:4c9f0a4f8fa351e69eab463beb2f515a", Skills = {"RL_C_MARKER"}, Seconds = 10, Refine = 11,
      Effects = {"AddDamage_SKID(1, 2566, 25)"},
      Description = "魔獸擺尾 +25%" },
    -- 羅斯特來福槍  iteminfo_new.lua L132218
    { Item = 810000, RuleId = "custom:0ed86fcff3a859e298c702466d16fc62", Skills = {"RL_C_MARKER"}, Seconds = 10, Refine = 11,
      Effects = {"AddDamage_SKID(1, 2571, 25)"},
      Description = "天神憤怒 +25%" },
    -- 羅斯特霰彈槍  iteminfo_new.lua L132193
    { Item = 820000, RuleId = "custom:564da45dbff453ac86338b6ccd81f390", Skills = {"RL_SLUGSHOT"}, Seconds = 10, Refine = 11,
      Effects = {"AddDamage_SKID(1, 2557, 25)"},
      Description = "粉碎風暴 +25%" },
    -- 屬性、體型與攻擊能力
    -- 蜂后寶石后冠  iteminfo_new.lua L356548
    { Item = 400936, RuleId = "custom:a2e86a9f24175feb810a50ba16bb80d0", Skills = {"PF_MEMORIZE"}, Seconds = 10, Jobs = {4067, 4074, 4261},
      Effects = {"AddSkillMDamage(10, 15)"},
      Description = "全屬性魔法傷害 +15%" },
    -- 風妖靈戒  iteminfo_new.lua L179265
    { Item = 490168, RuleId = "custom:30561d5799c857bbb86dfa00a1a9a8be", Skills = {"SO_SUMMON_VENTUS"}, Seconds = 120, Requires = {18980},
      Effects = {"AddSkillMDamage(4, 20)", "SubSkillDelay(2454, 400)"},
      Description = "風屬性魔法傷害 +20%，聖槍刺擊冷卻 −0.4 秒" },
    -- 冰封環戒  iteminfo_new.lua L24486
    { Item = 32278, RuleId = "custom:62a84f54797658fa97ff04a5c0295f59", Skills = {"SO_SUMMON_AQUA"}, Seconds = 60, Requires = {4318}, WeaponTypes = {10, 15, 23},
      Effects = {"AddSkillMDamage(1, 30)"},
      Description = "水屬性魔法傷害 +30%" },
    -- 遊俠石(披肩)  iteminfo_new.lua L190645
    { Item = 29431, RuleId = "custom:ab1c92496a555e31b19b05b76aa1769a", Skills = {"SN_WINDWALK"}, Seconds = 60, Requires = {29430},
      Effects = {"AddRangeAttackDamage(1, 5)"},
      Description = "遠距離物理傷害 +5%" },
    -- 元靈繼承者  iteminfo_new.lua L181099
    { Item = 400084, RuleId = "custom:bf6a7e490c125231a0b01bbc616eecac", Skills = {"KO_IZAYOI"}, Seconds = 40, Jobs = {4212, 4305}, Refine = 11,
      Effects = {"AddExtParam(1, 200, 100)"},
      Description = "MATK +100" },
    -- 元靈繼承者-LT  iteminfo_new.lua L283038
    { Item = 400548, RuleId = "custom:fa339fb6fc30515bbd86a27c5f9c489e", Skills = {"KO_IZAYOI"}, Seconds = 40, Refine = 12,
      Effects = {"AddExtParam(1, 200, 150)"},
      Description = "MATK +150" },
    -- 狄安娜外套  iteminfo_new.lua L138348
    { Item = 15430, RuleId = "custom:f1d54eb5cf795ce796d6b402c841b7f9", Skills = {"SU_SV_ROOTTWIST"}, Seconds = 3, Refine = 12,
      Effects = {"AddExtParam(1, 200, 100)"},
      Description = "MATK +100" },
    -- 元素外袍  iteminfo_new.lua L144805
    { Item = 15177, RuleId = "custom:3fbbec0440e85b5c9996f38dc57ee0d0", Skills = {"PF_DOUBLECASTING"}, Seconds = 60, Requires = {28608, 20820},
      Effects = {"AddExtParam(1, 200, 50)"},
      Description = "MATK +50" },
    -- 萬物與靈魂的真諦  iteminfo_new.lua L181014
    { Item = 400083, RuleId = "custom:cb39b883f7e3548fb656b475d25f8ae1", Skills = {"SJ_LIGHTOFSTAR"}, Seconds = 20, Jobs = {4239, 4302}, Refine = 11,
      Effects = {"AddDamage_CRI(1, 20)"},
      Description = "暴擊傷害 +20%" },
    -- 影子鐵匠鎧甲  iteminfo_new.lua L213881
    { Item = 24271, RuleId = "custom:9ff1ac03e8955016970a224957a0e967", Skills = {"BS_WEAPONPERFECT"}, Seconds = 50,
      Effects = {"AddDamage_Size(1, 0, 5 + {above6})",
                 "AddDamage_Size(1, 1, 5 + {above6})",
                 "AddDamage_Size(1, 2, 5 + {above6})",
                 "AddMDamage_Size(1, 0, 5 + {above6})",
                 "AddMDamage_Size(1, 1, 5 + {above6})",
                 "AddMDamage_Size(1, 2, 5 + {above6})"},
      Description = "全體型傷害 +5%，超過 +6 每 +1 再 +1%（台服門檻待驗證）" },
    -- 鬥氣纏身  iteminfo_new.lua L117117
    { Item = 480149, RuleId = "custom:bc5b27ecc69856d5a34498363d46ea1d", Skills = {"MO_EXPLOSIONSPIRITS"}, Seconds = 10, Requires = {4430},
      Effects = {"AddExtParam(1, 41, 150)"},
      Description = "ATK +150" },
    -- 鬥氣纏身-LT  iteminfo_new.lua L310805
    { Item = 480454, RuleId = "custom:0ab0c06ffd945c62bb285c68202ef4ce", Skills = {"MO_EXPLOSIONSPIRITS"}, Seconds = 10, Requires = {4430},
      Effects = {"AddExtParam(1, 41, 200)"},
      Description = "ATK +200" },
    -- 增強型鬥氣纏身  iteminfo_new.lua L383332
    { Item = 480869, RuleId = "custom:01ceb78abb99560281a1406d5a36fa2f", Skills = {"MO_EXPLOSIONSPIRITS"}, Seconds = 10, Requires = {4430},
      Effects = {"AddExtParam(1, 41, 200)"},
      Description = "ATK +200" },
    -- 魔鬼交易霰彈槍  iteminfo_new.lua L88189
    { Item = 28256, RuleId = "custom:9639702ab30e5d6888d32c4feeeea051", Skills = {"RL_P_ALTER"}, Seconds = 90, Refine = 9,
      Effects = {"AddExtParam(1, 41, 50)", "AddRangeAttackDamage(1, 10)"},
      Description = "ATK +50、遠距離物理傷害 +10%" },
    -- 地獄黑光格林機槍  iteminfo_new.lua L197882
    { Item = 28258, RuleId = "custom:5ec69f8497d35b97ac52f0c6ef84cade", Skills = {"RL_P_ALTER"}, Seconds = 90, Refine = 9,
      Effects = {"AddExtParam(1, 41, 50)", "AddRangeAttackDamage(1, 10)"},
      Description = "ATK +50、遠距離物理傷害 +10%" },
    -- 神話魔鬼交易霰彈槍  iteminfo_new.lua L129271
    { Item = 820001, RuleId = "custom:b2ead0ec1a4259e0a3a3e71cf97cf186", Skills = {"RL_P_ALTER"}, Seconds = 90, Refine = 9,
      Effects = {"AddExtParam(1, 41, 50)", "AddRangeAttackDamage(1, 10)"},
      Description = "ATK +50、遠距離物理傷害 +10%" },
    -- 神話地獄黑光格林機槍  iteminfo_new.lua L125522
    { Item = 830002, RuleId = "custom:89d2739cf72850f6b743b81a9c124128", Skills = {"RL_P_ALTER"}, Seconds = 90, Refine = 9,
      Effects = {"AddExtParam(1, 41, 50)", "AddRangeAttackDamage(1, 15)"},
      Description = "ATK +50、遠距離物理傷害 +15%" },
    -- 紅玫瑰左輪手槍  iteminfo_new.lua L43649
    { Item = 32302, RuleId = "custom:60b9ba78328456a89f3e812f75508074", Skills = {"RL_HEAT_BARREL"}, Seconds = 60, Refine = 11,
      Effects = {"AddExtParam(1, 52, 200)", "AddRangeAttackDamage(1, 15)"},
      Description = "CRI +20、遠距離物理傷害 +15%" },
    -- 神話紅玫瑰左輪手槍  iteminfo_new.lua L125548
    { Item = 800002, RuleId = "custom:f87e2ff201f55d688e58857f9ae5d27e", Skills = {"RL_HEAT_BARREL"}, Seconds = 60, Refine = 9,
      Effects = {"AddRangeAttackDamage(1, 20)"},
      Description = "遠距離物理傷害 +20%" },
    -- 生命循環戰靴(夜行使)  iteminfo_new.lua L366902
    { Item = 470392, RuleId = "custom:5422a182d9085f618c94e8c9c5de6e51", Skills = {"NW_HIDDEN_CARD"}, Seconds = 60, Requires = {490484},
      Effects = {"AddExtParam(1, 238, 25)"},
      Description = "CON +25" },
    -- 戰魂附魔與職業頭盔
    -- 戰魂(皇家禁衛軍)Lv.2  iteminfo_new.lua L58684
    { Item = 300026, RuleId = "custom:bfdf5862333d54ed95da1effefa08cc2", Skills = {"LG_EARTHDRIVE"}, Seconds = 60, Partners = {400031},
      Effects = {"AddDamage_SKID(1, 2310, 20)"},
      Description = "重壓盾擊 +20%" },
    -- 戰魂(皇家禁衛軍)Lv.3  iteminfo_new.lua L183135
    { Item = 300027, RuleId = "custom:ead93a406a57542aa69cb50538b2a287", Skills = {"LG_EARTHDRIVE"}, Seconds = 60, Partners = {400031},
      Effects = {"AddDamage_SKID(1, 2310, 60)"},
      Description = "重壓盾擊 +60%" },
    -- 戰魂(妖術師)Lv.2  iteminfo_new.lua L59322
    { Item = 300044, RuleId = "custom:1a9d28555bd652b3a42d64d04711dbf0", Skills = {"SO_STRIKING"}, Seconds = 60, Partners = {400029},
      Effects = {"AddDamage_SKID(1, 14, 30)", "AddDamage_SKID(1, 19, 30)", "AddDamage_SKID(1, 20, 30)"},
      Description = "火箭術、冰箭術、雷擊術 +30%" },
    -- 戰魂(妖術師)Lv.3  iteminfo_new.lua L59360
    { Item = 300045, RuleId = "custom:50c3e55ffddb526da045bdc0ecc98828", Skills = {"SO_STRIKING"}, Seconds = 60, Partners = {400029},
      Effects = {"AddDamage_SKID(1, 14, 60)", "AddDamage_SKID(1, 19, 60)", "AddDamage_SKID(1, 20, 60)"},
      Description = "火箭術、冰箭術、雷擊術 +60%" },
    -- 戰魂(叛亂者)Lv.1  iteminfo_new.lua L60172
    { Item = 300058, RuleId = "custom:4a72415bf7ad566990925be0c48984b0", Skills = {"RL_S_STORM"}, Seconds = 5, Partners = {400037},
      Effects = {"AddDamage_SKID(1, 2554, 20)"},
      Description = "強制驅逐 +20%" },
    -- 戰魂(叛亂者)Lv.2  iteminfo_new.lua L161148
    { Item = 300059, RuleId = "custom:6fffb65cf2105c3c9a97732e257a3eb3", Skills = {"RL_S_STORM"}, Seconds = 7, Partners = {400037},
      Effects = {"AddDamage_SKID(1, 2554, 40)"},
      Description = "強制驅逐 +40%" },
    -- 戰魂(叛亂者)Lv.3  iteminfo_new.lua L182788
    { Item = 300060, RuleId = "custom:5aa6685b8f8957aabe5bcc9895100c16", Skills = {"RL_S_STORM"}, Seconds = 10, Partners = {400037},
      Effects = {"AddDamage_SKID(1, 2554, 60)"},
      Description = "強制驅逐 +60%" },
    -- 戰魂(盧恩騎士)Lv.1  iteminfo_new.lua L58409
    { Item = 300022, RuleId = "custom:b9eb7f65bd5a5d93aef318aabd58c909", Skills = {"KN_TWOHANDQUICKEN"}, Seconds = 60, Partners = {400030},
      Effects = {"AddDamage_Size(1, 0, 5)", "AddDamage_Size(1, 1, 5)", "AddDamage_Size(1, 2, 5)"},
      Description = "對全體型物傷 +5%" },
    -- 戰魂(盧恩騎士)Lv.2  iteminfo_new.lua L183153
    { Item = 300023, RuleId = "custom:02eb14499d405067ae1ae364ec659e42", Skills = {"KN_TWOHANDQUICKEN"}, Seconds = 60, Partners = {400030},
      Effects = {"AddDamage_Size(1, 0, 7)", "AddDamage_Size(1, 1, 7)", "AddDamage_Size(1, 2, 7)"},
      Description = "對全體型物傷 +7%" },
    -- 戰魂(盧恩騎士)Lv.3  iteminfo_new.lua L58563
    { Item = 300024, RuleId = "custom:d48f972b642855d0818b7dabf79ac4e2", Skills = {"KN_TWOHANDQUICKEN"}, Seconds = 60, Partners = {400030},
      Effects = {"AddExtParam(1, 41, 40)", "AddDamage_Size(1, 0, 15)", "AddDamage_Size(1, 1, 15)", "AddDamage_Size(1, 2, 15)"},
      Description = "對全體型物傷 +15%、ATK +40" },
    -- 戰魂(基因學者)Lv.1  iteminfo_new.lua L58865
    { Item = 300031, RuleId = "custom:8a08c50146155334bcff6fc8e08fcc1e", Skills = {"GN_CARTBOOST"}, Seconds = 60, Partners = {400025},
      Effects = {"AddDamage_Size(1, 0, 5)", "AddDamage_Size(1, 1, 5)", "AddDamage_Size(1, 2, 5)"},
      Description = "對全體型物傷 +5%" },
    -- 戰魂(基因學者)Lv.2  iteminfo_new.lua L158910
    { Item = 300032, RuleId = "custom:de6fe799a997537c96745e88150632b3", Skills = {"GN_CARTBOOST"}, Seconds = 60, Partners = {400025},
      Effects = {"AddDamage_Size(1, 0, 7)", "AddDamage_Size(1, 1, 7)", "AddDamage_Size(1, 2, 7)"},
      Description = "對全體型物傷 +7%" },
    -- 戰魂(基因學者)Lv.3  iteminfo_new.lua L58940
    { Item = 300033, RuleId = "custom:6a2f2607d89c56e8aabcf3def9d31b93", Skills = {"GN_CARTBOOST"}, Seconds = 60, Partners = {400025},
      Effects = {"AddExtParam(1, 41, 40)", "AddDamage_Size(1, 0, 15)", "AddDamage_Size(1, 1, 15)", "AddDamage_Size(1, 2, 15)"},
      Description = "對全體型物傷 +15%、ATK +40" },
    -- 戰魂(十字斬首者)Lv.1  iteminfo_new.lua L58995
    { Item = 300034, RuleId = "custom:62946d889a785f49873726601f1e8aec", Skills = {"ASC_EDP"}, Seconds = 60, Partners = {400026},
      Effects = {"AddExtParam(1, 41, 20)"},
      Description = "ATK +20" },
    -- 戰魂(十字斬首者)Lv.2  iteminfo_new.lua L59005
    { Item = 300035, RuleId = "custom:6dbd65dcb84f593282adeb068ab3d230", Skills = {"ASC_EDP"}, Seconds = 60, Partners = {400026},
      Effects = {"AddExtParam(1, 41, 30)"},
      Description = "ATK +30" },
    -- 戰魂(十字斬首者)Lv.3  iteminfo_new.lua L59043
    { Item = 300036, RuleId = "custom:258beb0cce825459b8e4f3eae5b4c72f", Skills = {"ASC_EDP"}, Seconds = 60, Partners = {400026},
      Effects = {"AddExtParam(1, 41, 50)", "AddExtParam(1, 52, 100)"},
      Description = "ATK +50、CRI +10" },
    -- 戰魂(遊俠)Lv.1  iteminfo_new.lua L182844
    { Item = 300052, RuleId = "custom:623e6e7b64aa523fbedc6710d9c84ae3", Skills = {"RA_FEARBREEZE"}, Seconds = 60, Partners = {400034},
      Effects = {"AddRangeAttackDamage(1, 2)"},
      Description = "遠距離物傷 +2%" },
    -- 戰魂(遊俠)Lv.2  iteminfo_new.lua L182826
    { Item = 300053, RuleId = "custom:e10d73733cdc5ddb9aa49b1f63696ec1", Skills = {"RA_FEARBREEZE"}, Seconds = 60, Partners = {400034},
      Effects = {"AddRangeAttackDamage(1, 4)"},
      Description = "遠距離物傷 +4%" },
    -- 戰魂(遊俠)Lv.3  iteminfo_new.lua L59933
    { Item = 300054, RuleId = "custom:cf91d772131e57d3b5b827f7369b4848", Skills = {"RA_FEARBREEZE"}, Seconds = 60, Partners = {400034},
      Effects = {"AddRangeAttackDamage(1, 7)"},
      Description = "遠距離物傷 +7%" },
    -- 戰魂(日/月影忍者)Lv.1  iteminfo_new.lua L182768
    { Item = 300061, RuleId = "custom:387d5c9e38705d4d9f1e2a8472b6b0f0", Skills = {"KG_KAGEMUSYA"}, Seconds = 60, Partners = {400038},
      Effects = {"AddDamage_CRI(1, 5)"},
      Description = "暴擊傷害 +5%" },
    -- 戰魂(日/月影忍者)Lv.2  iteminfo_new.lua L182746
    { Item = 300062, RuleId = "custom:fcc0902681d1581d9b003123d09ca3a4", Skills = {"KG_KAGEMUSYA"}, Seconds = 60, Partners = {400038},
      Effects = {"AddDamage_CRI(1, 10)"},
      Description = "暴擊傷害 +10%" },
    -- 戰魂(日/月影忍者)Lv.3  iteminfo_new.lua L161166
    { Item = 300063, RuleId = "custom:5744ce8447ff55d896151e23fa91be2e", Skills = {"KG_KAGEMUSYA"}, Seconds = 60, Partners = {400038},
      Effects = {"AddDamage_CRI(1, 30)"},
      Description = "暴擊傷害 +30%" },
    -- 戰魂(機械工匠)Lv.1  iteminfo_new.lua L58792
    { Item = 300028, RuleId = "custom:c5862a634a435bc0953cd9cc030409d4", Skills = {"BS_ADRENALINE"}, Seconds = 60, Partners = {400024},
      Effects = {"AddExtParam(1, 52, 50)"},
      Description = "CRI +5" },
    -- 戰魂(機械工匠)Lv.2  iteminfo_new.lua L58819
    { Item = 300029, RuleId = "custom:ef113443864b5a45904b46c8585e35b8", Skills = {"BS_ADRENALINE"}, Seconds = 60, Partners = {400024},
      Effects = {"AddExtParam(1, 52, 100)"},
      Description = "CRI +10" },
    -- 戰魂(機械工匠)Lv.3  iteminfo_new.lua L58837
    { Item = 300030, RuleId = "custom:d7be5418e24854c4820f125bd6dd5719", Skills = {"BS_ADRENALINE"}, Seconds = 60, Partners = {400024},
      Effects = {"AddExtParam(1, 52, 200)", "AddDamage_CRI(1, 10)"},
      Description = "CRI +20、暴擊傷害 +10%" },
    -- 戰魂(魅影追蹤者)Lv.1  iteminfo_new.lua L161083
    { Item = 300037, RuleId = "custom:5d47817fceca5130913e50ed6f3e941d", Skills = {"SC_AUTOSHADOWSPELL"}, Seconds = 60, Partners = {400027},
      Effects = {"AddExtParam(1, 52, 50)"},
      Description = "CRI +5" },
    -- 戰魂(魅影追蹤者)Lv.2  iteminfo_new.lua L59179
    { Item = 300038, RuleId = "custom:68373b8ae5fe552a8c58ec03a0dd134d", Skills = {"SC_AUTOSHADOWSPELL"}, Seconds = 60, Partners = {400027},
      Effects = {"AddExtParam(1, 52, 100)"},
      Description = "CRI +10" },
    -- 戰魂(魅影追蹤者)Lv.3  iteminfo_new.lua L59244
    { Item = 300039, RuleId = "custom:737acd9c11b5540ea2443a3d31805f62", Skills = {"SC_AUTOSHADOWSPELL"}, Seconds = 60, Partners = {400027},
      Effects = {"AddExtParam(1, 52, 200)", "AddExtParam(1, 200, 30)"},
      Description = "CRI +20、MATK +30" },
    -- 戰魂(浪姬舞者&宮廷樂師)Lv.2  iteminfo_new.lua L60078
    { Item = 300056, RuleId = "custom:c9c650b43cec5ead9fd745ae29f2b22d", Skills = {"MI_RUSH_WINDMILL", "WA_MOONLIT_SERENADE"}, Seconds = 60, Partners = {400035, 400036},
      Effects = {"SetIgnoreDefClass_Percent(0, 25)"},
      Description = "忽略一般階級物防 25%" },
    -- 戰魂(浪姬舞者&宮廷樂師)Lv.3  iteminfo_new.lua L60126
    { Item = 300057, RuleId = "custom:575dee0101c85e52bdcdf01cf1bdbbd5", Skills = {"MI_RUSH_WINDMILL", "WA_MOONLIT_SERENADE"}, Seconds = 60, Partners = {400035, 400036},
      Effects = {"SetIgnoreDefClass_Percent(0, 50)"},
      Description = "忽略一般階級物防 50%" },
    -- 邊界符文冠冕的其他職業
    -- 邊界符文冠冕(深淵追跡者)  iteminfo_new.lua L400782
    { Item = 400980, RuleId = "custom:8f46ae62f0cc5400b2770221e2c7b68c", Skills = {"ABC_ABYSS_SLAYER"}, Seconds = 150, Partners = {510192}, Grade = 4, Sum = 24, Learned = {{6515, 5}},
      Effects = {"AddDamage_SKID(1, 6515, 3 * {weapon})", "AddDamage_SKID(1, 6522, 3 * {weapon})", "AddDamage_SKID(1, 5321, 3 * {weapon})"},
      FollowUp = "一般近距離普攻有 8% 機率追加深淵之焰 Lv.5",
      Description = "武器每 +1，深淵之焰、深淵墳場各 +3%" },
    -- 邊界符文冠冕(元素支配者)  iteminfo_new.lua L400852
    { Item = 400982, RuleId = "custom:8699d94bc6f45d7684da1b7a5c7472b2", Skills = {"SO_SPELLFIST"}, Seconds = 150, Partners = {540110}, Grade = 4, Sum = 24, Learned = {{13, 10}},
      Effects = {"AddSkillDelay(13, 2000)", "AddDamage_SKID(1, 13, 75 * {weapon})", "AddDamage_SKID(1, 5220, 7 * {weapon})"},
      FollowUp = "聖靈召喚有 60% 機率追加靈魂連擊 Lv.5",
      Description = "武器每 +1，聖靈召喚 +75%、靈魂連擊 +7%。聖靈召喚冷卻 +2 秒" },
    -- 邊界符文冠冕(樞機主教)  iteminfo_new.lua L400887
    { Item = 400983, RuleId = "custom:2adf94e1f49f529d85b20bdb93f92eac", Skills = {"CD_REPARATIO"}, Seconds = 60, Partners = {550176}, Grade = 4, Sum = 24, Learned = {{2040, 10}},
      Effects = {"AddDamage_SKID(1, 2040, 35 * {weapon})"},
      FollowUp = "神聖花雨追加謳歌 Lv.10",
      Description = "武器每 +1，謳歌 +35%" },
    -- 邊界符文冠冕(天籟頌者&樂之舞靈)  iteminfo_new.lua L400993
    { Item = 400986, RuleId = "custom:256c2323f09e582581e3e1165737e1c2", Skills = {"TR_MYSTIC_SYMPHONY"}, Seconds = 150, Partners = {580087, 570087}, Grade = 4, Sum = 24,
      Effects = {"SubSkillDelay(2418, 1500)",
                 "AddDamage_SKID(1, 5353, 20)",
                 "AddDamage_SKID(1, 5354, 20)",
                 "AddDamage_SKID(1, 2418, 150 + 75 * {weapon})",
                 "AddDamage_HIT(1, 2 * {weapon})",
                 "AddRangeAttackDamage(1, 8 * {weapon})"},
      Description = "玫瑰箭矢 +20%、大暴雨 +150% 且冷卻 −1.5 秒。武器每 +1 再加命中物傷 2%、遠距離物傷 8%、大暴雨 75%" },
    -- 邊界符文冠冕(疾風忍者&流浪忍者)  iteminfo_new.lua L401028
    { Item = 400987, RuleId = "custom:a14bfc7f9fe5597d9403eb47000e01a7", Skills = {"SS_HITOUAKUMU"}, Seconds = 90, Partners = {650058}, Grade = 4, Sum = 24, Learned = {{5484, 10}},
      Effects = {"AddDamage_SKID(1, 5484, 25)",
                 "AddDamage_SKID(1, 3009, 125 + 85 * {weapon})",
                 "SubSkillDelay(3009, 2500)",
                 "AddDamage_HIT(1, 2 * {weapon})",
                 "AddRangeAttackDamage(1, 8 * {weapon})"},
      FollowUp = "風魔飛鏢之飛舞追加構築 Lv.10",
      Description = "構築 +25%、飛舞 +125% 且冷卻 −2.5 秒。武器每 +1 再加命中物傷 2%、遠距離物傷 8%、飛舞 85%" },
    -- 邊界符文冠冕(生命締造者)  iteminfo_new.lua L400713
    { Item = 400978, RuleId = "custom:f0b0ebacceb35100a7bfd7e5d9b93b9b", Skills = {"BO_RESEARCHREPORT"}, Seconds = 150, Partners = {590107}, Grade = 4, Sum = 24, Learned = {{6005, 5}},
      Effects = {"AddDamage_HIT(1, 2 * {weapon})", "AddMeleeAttackDamage(1, 8 * {weapon})"},
      FollowUp = "星塵炸裂追加爆炸炸藥 Lv.5",
      Description = "武器每 +1，命中物傷 +2%、近距離物傷 +8%" },
    -- 邊界符文冠冕(聖裁者)  iteminfo_new.lua L400923
    { Item = 400984, RuleId = "custom:bd758c282ac759d19b7ba156143f68a0", Skills = {"IQ_MASSIVE_F_BLASTER"}, Seconds = 15, Partners = {560081}, Grade = 4, Sum = 24,
      Effects = {"SubSkillDelay(5244, 200)",
                 "SubSkillDelay(6519, 300)",
                 "AddExtParam(1, 52, 20 * {weapon})",
                 "AddExtParam(1, 253, {weapon})",
                 "AddRangeAttackDamage(1, 5 * {weapon})"},
      Description = "武器每 +1，CRI +2、C.Rate +1、遠距離物傷 +5%。爆破衝擊冷卻 −0.2 秒、烈焰爆彈 −0.3 秒" },
    -- 邊界符文冠冕(風鷹狩獵者)  iteminfo_new.lua L400958
    { Item = 400985, RuleId = "custom:87620616a8615c4abb848a100b879d8b", Skills = {"WH_WILD_WALK"}, Seconds = 30, Partners = {700119}, Grade = 4, Sum = 24,
      Effects = {"SubSkillDelay(5330, 150)",
                 "AddExtParam(1, 52, 30 * {weapon})",
                 "AddExtParam(1, 253, {weapon})",
                 "AddDamage_CRI(1, 4 * {weapon})"},
      Description = "武器每 +1，CRI +3、C.Rate +1、暴擊傷害 +4%。毀滅風暴冷卻 −0.15 秒" },
    -- 邊界符文冠冕(夜行使)  iteminfo_new.lua L401063
    { Item = 400988, RuleId = "custom:7c619dab26715b39a312f247505a302f", Skills = {"NW_HIDDEN_CARD"}, Seconds = 150, Partners = {810049}, Grade = 4, Sum = 24, Learned = {{5500, 4}},
      Effects = {"AddExtParam(1, 52, 250)",
                 "AddExtParam(1, 253, 15)",
                 "AddIgnore_RES_RacePercent(0, 15)",
                 "AddIgnore_RES_RacePercent(1, 15)",
                 "AddIgnore_RES_RacePercent(2, 15)",
                 "AddIgnore_RES_RacePercent(3, 15)",
                 "AddIgnore_RES_RacePercent(4, 15)",
                 "AddIgnore_RES_RacePercent(5, 15)",
                 "AddIgnore_RES_RacePercent(6, 15)",
                 "AddIgnore_RES_RacePercent(7, 15)",
                 "AddIgnore_RES_RacePercent(8, 15)",
                 "AddIgnore_RES_RacePercent(9, 15)"},
      Description = "CRI +25、C.Rate +15、忽略非玩家種族物理抵抗力 15%" },
    -- 邊界符文冠冕(天帝)  iteminfo_new.lua L401098
    { Item = 400989, RuleId = "custom:18bc1c03854355998aecabb64506d357", Skills = {"SKE_ENCHANTING_SKY"}, Seconds = 150, Partners = {540111}, Grade = 4, Sum = 24, Learned = {{5502, 5}, {5467, 5}},
      Effects = {"AddExtParam(1, 52, 150)", "AddExtParam(1, 253, 10)"},
      FollowUp = "天晨一陽追加天氣神陽與天陽 Lv.5",
      Description = "CRI +15、C.Rate +10" },
    -- 需另判斷觸發機率
    -- 機械鋁合金改造靴  iteminfo_new.lua L108719
    { Item = 470120, RuleId = "custom:96b8b8cf174450a6af931d05a318e466", Skills = {"NC_ARMSCANNON", "GN_CARTCANNON"}, Seconds = 10, Requires = {32259}, Chance = 3,
      Effects = {"AddRangeAttackDamage(1, 30)"},
      Description = "遠距離物傷 +30%" },
    -- 機械鋁合金改造靴  iteminfo_new.lua L108719
    { Item = 470120, RuleId = "custom:e36adbba479f54dfbd3c43f1f1938819", Skills = {"NC_AXETORNADO", "GN_CART_TORNADO"}, Seconds = 10, Requires = {28429}, Chance = 3,
      Effects = {"AddMeleeAttackDamage(1, 30)"},
      Description = "近距離物傷 +30%" },
    -- 幻影聖光之戟  iteminfo_new.lua L115226
    { Item = 630006, RuleId = "custom:8a0557eebbd15ebe9f61f5350f56dc60", Skills = {"LG_OVERBRAND"}, Seconds = 10, Requires = {450145}, Sum = 22, Chance = 0,
      Effects = {"AddExtParam(1, 41, 50)", "RaceAddDamage(5, 50)", "RaceAddDamage(6, 50)"},
      Description = "ATK +50，對魚貝型與惡魔型物傷 +50%" },
    -- 幻影黃金勒克斯手槍  iteminfo_new.lua L158634
    { Item = 32301, RuleId = "custom:7820ea4cab8c5ea68601cbc1e229447e", Skills = {"RL_FIREDANCE"}, Seconds = 10, Requires = {19344}, Sum = 22, Chance = 0,
      Effects = {"AddExtParam(1, 41, 100)", "AddRangeAttackDamage(1, 15)"},
      Description = "ATK +100、遠距離物傷 +15%" },
    -- 幻影屠殺者格林機槍  iteminfo_new.lua L158711
    { Item = 28254, RuleId = "custom:936a8972478a5412ad95a28ecf4a279d", Skills = {"RL_R_TRIP"}, Seconds = 10, Requires = {22190}, Sum = 22, Chance = 0,
      Effects = {"AddExtParam(1, 41, 50)", "RaceAddDamage(2, 50)", "RaceAddDamage(6, 50)"},
      Description = "ATK +50，對動物型與惡魔型物傷 +50%" },
    -- 影子盜賊耳環  iteminfo_new.lua L241231
    { Item = 28391, RuleId = "custom:4d3e848938a65a52b75e2a9d2bb45cc1", Skills = {"TF_THROWSTONE"}, Seconds = 5, Chance = 20,
      Effects = {"AddExtParam(1, 41, 30 + 10 * {refine})", "AddExtParam(1, 50, 30 + 10 * {refine})"},
      Description = "ATK、FLEE 各 +30，精煉每 +1 各再 +10" },
    -- 影子弓箭手耳環  iteminfo_new.lua L242376
    { Item = 28392, RuleId = "custom:ac1f436832145994900710905c43c0d6", Skills = {"AC_DOUBLE"}, Seconds = 5, Chance = 20,
      Effects = {"AddExtParam(1, 41, 30 + 10 * {refine})", "AddExtParam(1, 49, 30 + 10 * {refine})"},
      Description = "ATK、HIT 各 +30，精煉每 +1 各再 +10" },
}
