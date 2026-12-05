# Microsoft Store 上架步驟

## 一、註冊開發者帳號（只要做一次）

1. 到 https://storedeveloper.microsoft.com 用 Microsoft 帳號註冊「個人」開發者帳號（目前免費）。
2. 完成身分驗證（可能需要上傳證件、自拍），通常幾天內審核完。

## 二、保留應用程式名稱

1. 進入 Partner Center → 「應用程式和遊戲」→「新增產品」→「MSIX 或 PWA 應用程式」。
2. 輸入要保留的名稱。名稱必須是全商店唯一的。
   - 建議**不要**把「TFT」或「聯盟戰棋」當成名稱的主體，這是 Riot Games 的商標，審核可能以侵權為由退件。
     可以取自己的名字，再在描述裡寫「適用於聯盟戰棋」。
3. 保留後，到該產品的「產品管理 → 產品身分識別」頁面，記下這四個值：
   - `Package/Identity/Name`
   - `Package/Identity/Publisher`（`CN=` 開頭）
   - `Package/Properties/PublisherDisplayName`
   - 保留的應用程式名稱

## 三、打包

在專案資料夾執行（目前保留的身分）：

```powershell
powershell -ExecutionPolicy Bypass -File packaging\build-msix.ps1 -IdentityName "Pangolin.tacticstools" -Publisher "CN=C97F1B69-7A3F-4D23-BF89-A5546F319DE7" -PublisherDisplayName "Pangolin" -DisplayName "tactics tools"
```

產生的檔案在 `target\msix\tft-tool_<版本>_x64.msix`。不需要自己簽章，商店會幫忙簽。

每次發新版前先改 `Cargo.toml` 的 `version`，商店不接受版本號相同或更低的套件。

## 四、建立送審

在 Partner Center 的產品頁面按「開始提交」，依序填寫：

### 定價和可用性
- 價格：免費
- 市場：自己選（例如台灣、香港，或全部市場）

### 屬性
- 類別：工具 或 遊戲 → 指南（Reference）
- 隱私權政策網址：`https://github.com/junior941230/tft-tool/blob/master/PRIVACY.md`

### 年齡分級
- 填問卷：沒有暴力、色情、使用者互動、不分享位置、不收集個資 → 通常會得到「3+」。

### 套件
- 上傳 `target\msix\tft-tool_<版本>_x64.msix`。
- 會出現「runFullTrust 是受限制的功能」，要填用途說明，可以填：

  > 這是一個以 Rust 撰寫的傳統 Win32 桌面應用程式（非 UWP），需要 runFullTrust 才能執行。程式只會從公開網站下載遊戲統計資料並顯示，不存取使用者檔案或其他系統資源。

### 商店清單（語言：中文（台灣））

**描述**（可以照這段改）：

> 快速查詢聯盟戰棋（Teamfight Tactics）的對戰統計。
>
> - 熱門陣容：平均名次、前四率、吃雞率，點開看核心英雄、推薦裝備、等級與名次分布
> - 英雄、裝備、羈絆統計，可依模式（積分／雙人作戰）、牌位、版本篩選
> - 英雄依費用、裝備依一般／聖光／神化／徽章篩選
> - 中英文模糊搜尋
> - 先顯示上次的資料再背景更新，開啟和切換都很快
>
> 資料來源：tactics.tools、Community Dragon、Riot Data Dragon。
>
> 本程式為玩家製作的非官方工具，與 tactics.tools 網站及 Riot Games 沒有任何關聯，也未經其認可。
>
> tactics tools isn't endorsed by Riot Games and doesn't reflect the views or opinions of Riot Games or anyone officially involved in producing or managing Riot Games properties. Riot Games, and all associated properties are trademarks or registered trademarks of Riot Games, Inc.

（目前保留的名稱是 `tactics tools`，如果之後改名，記得一起換掉。）

**螢幕擷取畫面**：至少 1 張，建議 1920x1080 或 1366x768 以上，可以直接用程式畫面截圖。

**商店圖示**：`packaging\Assets\StoreListing300.png`（300x300）。

### 送出
審核通常 1～3 個工作天。通過後就能在 Microsoft Store 搜尋到，從商店安裝不會出現 SmartScreen 警告。

## 注意事項

- **資料來源授權**：程式直接使用 tactics.tools 的公開 API。上架等於公開散布，建議先聯絡 tactics.tools 取得同意，避免日後對方封鎖或要求下架。
- **Riot 的規定**：Riot 允許玩家製作免費的社群工具，但要附上上面那段免責聲明，也不能讓人以為是官方產品。
