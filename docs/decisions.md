# Qarorlar

Reja: "Bek Desktop" ish topshirig'i. Bu yerda uning 11-bo'limidagi savollarning javobi, 3-bo'limdan amalda o'zgargan joylar va yo'l-yo'lakay olingan qarorlar turadi. Nima qayerda sinalgani `docs/testing.md` da.

## 11-bo'limdagi taxminlar

### Kompozitor sozlamalari qayerdan o'qiladi

**Javob:** `cosmic-config` tizim sozlamalarini `XDG_DATA_DIRS` dagi papkalarning `cosmic/<nom>/v<versiya>/<kalit>` yo'lidan o'qiydi. Foydalanuvchinikini `XDG_CONFIG_HOME` dan, holat fayllarini `XDG_STATE_HOME` dan oladi. Ularni faqat bitta jarayonga berish mumkin.

Avval manba kodidan `HOST_XDG_CONFIG_HOME` ishlaydi deb o'ylangan edi. Yig'ilgan kompozitorda `strace` buni rad etdi: u faqat Flatpak ichida o'qiladi (`FLATPAK_ID` bo'lsa), kompozitor esa `~/.config/cosmic` ga yozib qo'ydi.

**Qaror:** `/usr/lib/bek-desktop/bek-comp` o'ramasi kompozitor va portalga quyidagilarni beradi:

- `XDG_DATA_DIRS=/usr/share/bek-desktop:…`
- `XDG_CONFIG_HOME=~/.config/bek-desktop/compositor`
- `XDG_STATE_HOME=~/.local/state/bek-desktop/compositor`

Kompozitor yorliq bilan ochadigan dasturga bu qiymatlar o'tib ketmasligi kerak. Shu sabab terminal, fayllar, sozlamalar va qulf `bek-session --own <buyruq>` orqali ochiladi, u foydalanuvchining o'z qiymatlarini qaytaradi. Foydalanuvchining `xkb` papkasi va `user-dirs.dirs` fayliga havola qo'yiladi. Yonida haqiqiy COSMIC bo'lsa, sozlamalar aralashmaydi.

Mavzu fayllari formati **v2** (`com.system76.CosmicTheme.{Light,Dark}/v2`), qolganlari v1.

### Portal va `XDG_CURRENT_DESKTOP`

**Qaror:** `XDG_CURRENT_DESKTOP=Bek:GNOME`.

- Chrome va VS Code (Electron) parol omborini shu ro'yxatdan tanlaydi. Ikkalasi ham birinchi ochilishda `gnome-keyring` dan yangi ombor so'radi, ya'ni parollar o'sha yerda saqlanadi.
- Birinchi nom `Bek` bo'lgani uchun `xdg-desktop-portal` `bek-portals.conf` ni oladi: `default=bek;gtk;`, `Secret=gnome-keyring`.
- Ikkinchi nom sabab bizda yo'q oltita interfeysga (Background, Clipboard, GlobalShortcuts, InputCapture, Usb, Wallpaper) GNOME portali tanlanib qolar edi. U GNOME Shell'siz ishlamaydi, shuning uchun ular `none` qilib qo'yildi.
- `gnome-keyring` ning avtomatik ishga tushish yozuvlari ham `OnlyShowIn=GNOME` bilan yozilgan, ular endi ishlaydi. Ubuntu'ning boshqa autostart yozuvlari ko'rib chiqildi: GNOME uchun yozilganlardan faqat keyring va (yoqilgan bo'lsa) Orca ishga tushadi.
- Dasturlar ro'yxati faqat birinchi nomga qaraydi. Aks holda GNOME Sozlamalari ham ko'rinib qolar edi, u esa bu sessiyada ishlamaydi.

**Patch:** portal o'zini D-Bus'da `org.freedesktop.impl.portal.desktop.cosmic` deb ataydi. Shu nomda qolsa, bizning paket haqiqiy COSMIC paketi bilan bitta faylni talashadi. `vendor/patches/xdg-desktop-portal-cosmic/0001-a-name-of-its-own.patch` nomni `….desktop.bek` ga almashtiradi. Patch bitta qator.

### Oyna ramkalari

**Javob:** mos keladi, ramkaning o'zi uchun patch kerak emas. Sarlavha foni va burchak radiusi Bek tokenlaridan yasalgan mavzudan (`vendor/theme` generatori) olinadi, yorug' mavzu va aksent darhol almashadi. Fayl tanlash va ekran ulashish oynalari ham shu mavzuda.

Ikki narsa sozlandi:

- Ramka tugmalarining rasmi COSMIC'ning o'z ikonka to'plamidan olinadi, u Ubuntu arxivida yo'q va tugmalar ko'rinmay qolgan edi. Mavzuda `icon_theme` endi `Adwaita`, paket `adwaita-icon-theme` ga bog'langan.
- Ish stollari odatda vertikal, `Super+Ctrl+chap/o'ng` esa faqat gorizontal joylashuvda ishlaydi. Boshlang'ich qiymat gorizontal.

### 4K monitorda chizish

**Javob:** sig'adi. O'lchov `cargo run --release -p bek-surface --example frames`, 4 yadroli server protsessorida, videokartasiz, 1000 qatorli ro'yxat:

| Oyna | Scroll kadri (o'rtacha / 95 %) | Butun sahifa qayta chizilsa |
| --- | --- | --- |
| Telefon o'lchami, 100 % | 1,3 / 1,5 ms | 27 ms |
| Full HD | 1,7 / 1,8 ms | 28 ms |
| 2560×1440, 125 % | 2,1 / 2,2 ms | 38 ms |
| 4K, 150 % | 3,0 / 3,2 ms | 42 ms |
| 4K, 200 % | 3,2 / 4,4 ms | 45 ms |

Talab 60 Hz da 16 ms, 120 Hz da 8 ms. Scroll ikkalasiga ham sig'adi, chunki faqat o'zgargan joy chiziladi. Butun sahifa faqat mavzu yoki oyna o'lchami almashganda qayta chiziladi, unda bitta-ikkita kadr tushib qoladi. Subsurface'ga ajratish kerak bo'lmadi.

### Kompozitorning ikki patch'i

`vendor/patches/cosmic-comp` da, ikkalasi ham boshqa yo'l bilan hal bo'lmagani uchun:

- **0001:** ekran yarmiga qo'yilgan oyna yana o'sha tomonga surilsa, COSMIC uni boshqa ish stoliga olib ketadi va oyna ko'zdan yo'qoladi. Endi yonidagi monitorga o'tadi, Ubuntu'dagidek.
- **0002:** virtual klaviatura yozganidan keyin foydalanuvchining tili birinchisiga qaytib qolar edi. `Super+V` tanlangan narsani aynan shunday joylaydi, shuning uchun til saqlanadigan qilindi.

## Rejadan farq qilgan joylar

| Rejada | Amalda | Sabab |
| --- | --- | --- |
| `cosmic-client-toolkit` | `cosmic-protocols` to'g'ridan-to'g'ri | toolkit eski `smithay-client-toolkit` 0.20 ga bog'langan, bizda 0.21 |
| Ovoz PipeWire orqali | PipeWire'ga `pactl`, `pacat` va GStreamer orqali | `unsafe` bog'lamalarsiz, PipeWire'ning Pulse eshigi yetarli |

## GNOME'ga tegmaslik

- **GSettings:** sessiyada `DCONF_PROFILE=/usr/share/bek-desktop/dconf-profile`. Profil ikki qavat: `user-db:bek` ustida, `user-db:user` ostida. GNOME sozlamalari o'qiladi, yozuv esa `~/.config/dconf/bek` ga tushadi.
- **Standart dasturlar:** `~/.config/bek-mimeapps.list` ga yoziladi, `mimeapps.list` o'zgarmaydi.
- **Sessiya tugaganda** foydalanuvchi systemd'siga qo'shilgan o'zgaruvchilar olib tashlanadi, keyingi GNOME sessiyasi ularni ko'rmaydi.
- **Paket** faqat `/usr` ga yozadi, `postinst` yoki `prerm` skriptlari yo'q.

## Ubuntu'dan kelgan odam uchun

- **Birinchi ishga tushish:** qobiq GNOME'dan dock sozlamasini (`dash-to-dock`), mahkamlangan dasturlarni va klaviatura tillarini bir marta o'qib oladi (`services/src/gnome.rs`), GNOME'ga hech narsa yozmaydi. Ikonka to'plami har safar GNOME'nikidan olinadi, `~/.icons` ham.
- **Panel ikki xil:** odatda Ubuntu'dagidek, dasturlar pastdagi dockda, qolgani tepa panelda. Sozlamalar → Ko'rinishda avvalgi bitta panelga qaytsa bo'ladi.
- **Dock yashirinishi:** oyna dock joyiga tegsa, dock ketadi. Buni qobiq kompozitor aytadigan oyna joyidan hisoblaydi. Sichqoncha pastki chetda 80 ms tursa, dock chiqadi. Chetni sezadigan 1 px'lik yuza dockdan keyin ochiladi, ya'ni uning ustida turadi: aks holda qimirlamay turgan sichqonchaning dockka o'tgani aytilmaydi va dock qaytib ketadi.
- **Yorliqlar:** jadval `services/src/shortcuts.rs` da, Ubuntu 26.04 yorliqlari bo'yicha. `Super+V` Ubuntu'da bildirishnomalar edi, bizda Windows'dagidek nusxalanganlar tarixi, bildirishnomalar `Super+N` va `Super+M` da. Foydalanuvchining o'z buyruqlari Sozlamalar → Yorliqlarda qo'shiladi.
- **Quvvat tugmasi:** qobiq uni logind'dan oladi (`handle-power-key`), bosilsa quvvat menyusi chiqadi. Aks holda tizim kompyuterni so'ramasdan o'chiradi. Ekran qulflangan bo'lsa, tugma hech narsa qilmaydi, uzoq bosish esa har doimgidek o'chiradi.
- **Faol oyna hoshiyasi** o'chirilgan (`active_hint = 0`): foydalanuvchiga yoqmadi, Ubuntu'da ham yo'q. Faol oynani soyasi va sarlavhasi ajratadi.
- **Oyna tugmalari:** GTK dasturlari ularni `button-layout` dan oladi. Ubuntu uchala tugmani faqat `ubuntu` nomli sessiyaga beradi, GNOME'ning o'zida faqat yopish bor. Shu sabab qiymat sessiyaning o'z dconf qavatiga yoziladi.
- **Muhit:** sessiya login qobig'i orqali qayta boshlanadi, aks holda `~/.profile` o'qilmaydi va `~/.cargo/bin` kabi yo'llar `PATH` da bo'lmaydi.

## Nusxalanganlar tarixi

- `ext-data-control` orqali kuzatiladi. Kompozitor uni qumdonda (sandbox) ishlamaydigan har qanday dasturga beradi, bizning tarixdan qat'i nazar.
- Parol deb belgilangan (`x-kde-passwordManagerHint`) narsa olinmaydi. Qolgani faqat xotirada turadi, ko'pi bilan 50 ta va 96 MB. Mahkamlangani `~/.local/share/bek/clips` da, faqat egasi o'qiydigan qilib saqlanadi.
- Nusxalagan dastur yopilsa, clipboard bo'shab qolmaydi: qobiq oxirgi narsani qayta beradi, GNOME'dagidek.
- Tanlangan narsa darhol joylanadi: `Ctrl+V`, terminalda `Ctrl+Shift+V` bosiladi. Terminal ekani `.desktop` faylidagi `TerminalEmulator` toifasidan bilinadi, VS Code ichidagi terminal bunga kirmaydi.

## O'zi o'rnatgan dasturlar

- **Nima kiradi:** Ubuntu bilan kelmagan hamma narsa (`services/src/installed.rs`). `.deb` uchun belgi ikkita: paket Ubuntu omborlarining birortasida yo'q va qo'lda o'rnatilgan. Kutubxonalar shu bilan ro'yxatga tushmaydi. Snap'dan tizim bilan kelganlari, Flatpak'dan runtime'lar chiqmaydi. Uy papkasidagi `.desktop` fayllar ham kiradi, chunki ularni hech bir paket menejeri ko'rsatmaydi.
- **O'chirish** har birining o'z vositasi bilan: `apt-get remove`, `snap remove` (`pkexec` orqali, parolni qobiq so'raydi), `flatpak uninstall`. Birga o'chadigan paketlar oldindan aytiladi. `purge` qilinmaydi, sozlamalar qoladi.
- **Uy papkasidagi dastur** o'chirilmaydi, chiqindi qutisiga o'tadi. Uning papkasi faqat aniq o'ziniki bo'lsa va boshqa dastur undan foydalanmasa qo'shiladi.

## Paneldagi o'lchagichlar

- CPU, GPU, RAM va Swap'ning o'zgarganini hech narsa xabar qilmaydi, shuning uchun ular har 2 soniyada o'qiladi. "Taymer bilan so'ramaymiz" qoidasidan yagona istisno shu. Panel faqat ko'rinadigan son o'zgarganda qayta chiziladi, o'lchagich o'chirilsa oqim ham to'xtaydi.
- **GPU:** AMD `gpu_busy_percent` faylidan, NVIDIA bir marta ishga tushib turadigan `nvidia-smi --loop` dan o'qiladi. NVML kutubxonasi `unsafe` talab qiladi. Intel bu sonni oddiy foydalanuvchiga bermaydi, u yerda GPU ko'rinmaydi.
- Faqat monitor ulangan karta so'raladi: noutbukning uxlab yotgan ikkinchi kartasini so'rash uni uyg'otadi.
- RAM'da "band" deb `MemAvailable` dan tashqarisi olinadi: fayl keshi dastur so'raganda darhol bo'shaydi.

## Harakat

- **Chastota:** kompozitor monitorning "afzal" rejimini oladi, 240 Hz monitorda bu ko'pincha 60 Hz bo'ladi. Qobiq monitorlar to'plamini birinchi ko'rganda shu o'lchamdagi eng tez rejimni qo'yadi va buni eslab qoladi, keyin foydalanuvchi tanlagani o'zgarmaydi.
- **Yuzalar:** ochilib-yopiladigan oynachalar va dockni kompozitor suradi va shaffoflaydi (layer-shell chekkasi va `alpha-modifier`), sahifa qayta chizilmaydi. Shuning uchun kadr narxi monitor o'lchamiga bog'liq emas.
- **Sahifa ichidagi harakat** (ikonka kattalashishi, kelgan bildirishnoma) dasturiy chiziladi: 2560 px dockda kadr o'rtacha 0,7 ms, eng ko'pi 1,8 ms. 240 Hz uchun chegara 4,2 ms.
- **Kadr vaqti:** keyingi kadr taymer bilan emas, kompozitorning "kadr ko'rindi" xabari bilan boshlanadi (`Wayland::paced`). Avval harakat 166 Hz bilan cheklangan va xabarni kutib protsessorni band qilib turar edi.

## Sessiya

- `cosmic-comp` yangi oynani monitorning 2/3 qismigacha kichraytiradi, telefon ilovasi unda kesilib qoladi. Oyna chiqish paytida eng katta o'lchamini o'zi aytadi, chiqqach bu cheklovni olib tashlaydi.
- `cargo xtask nested` kompozitorga buyruq bermaydi: buyruq bilan ishga tushsa, u "kiosk" rejimiga o'tadi va hamma yorliqni o'chiradi. Ekran nomlari alohida runtime papkadan topiladi.
- `bek-shell` va `bek-lock` alohida systemd xizmatlari, `Restart=always`. Bittasi yiqilsa, oynalar joyida qoladi.
- Ikkinchi `bek-shell` ishga tushsa, darhol tugaydi, ikkita panel chiqmaydi.
- Parol alohida, darhol tugaydigan jarayonda tekshiriladi. Qulf jarayoni o'ldirilsa, ekran qulflangan qoladi va qulf qayta ochiladi.
- Bek'dan chiqish `systemctl --user stop bek-session.target` orqali.
- Kompozitor tayyor bo'lishi bilan `xdg-desktop-portal` va uning GTK qismi qayta boshlanadi. Chiqishda qolgan bir dastur portalni ekransiz so'rab qo'ysa, GTK qismi ochilmaydi, D-Bus esa uni ikki daqiqa kutadi va yangi sessiyadagi har bir dastur shu kutishga tushadi. Faqat portalni qayta boshlash yetmaydi.
- Bluetooth agenti alohida oqimda ro'yxatdan o'tadi: Bluetooth'i yo'q kompyuterda D-Bus xizmatni 25 soniya kutadi, panel esa shuni kutib turmasligi kerak.
- Bosilgan dastur oynasi chiqquncha (ko'pi bilan 20 soniya) panelda "ochilyapti" bo'lib turadi va qayta bosilsa, ikkinchi marta ochilmaydi.
- Wi-Fi tarmog'iga ulanish oxirigacha kuzatiladi: parol noto'g'ri bo'lsa, u saqlanmaydi va qayta so'raladi.

## Ilovalar

- **Fayllar:** ilova faqat umumiy papkalarni (Rasmlar, Videolar, Musiqa, Hujjatlar, Yuklamalar) ko'radi. Boshqa joydagi fayl ochilsa, nusxasi beriladi.
- **MimeType:** faqat Bek Fayllar ro'yxatdan o'tgan. Rasmlar, Musiqa va Eslatmalar ochiladigan faylni argument sifatida qabul qilmaydi, ularni ro'yxatga qo'yish ishlamaydigan "Bilan ochish" bandini berar edi.
- **Drag-and-drop:** matn ikki tomonga ishlaydi. Tashqaridan tashlangan faylni ilova manifestida `takes = ["files"]` bo'lsagina oladi, hozir bunday ilova faqat Chittak. Ilovadan tashqariga fayl sudrash uchun `bek:phone` ga buyruq qo'shilmadi: ilova sahifasida qatorni `data-file="Documents/a.txt"` deb belgilaydi, `bek-run` faqat umumiy papkalardagi faylni, faqat nusxa sifatida beradi. Hozir buni Fayllar qiladi.
- **Kamera:** kompyuterda bitta kamera "orqa" kamera hisoblanadi. Undan sekundiga kamida 24 kadr beradigan eng katta o'lcham so'raladi, ko'pi bilan Full HD: o'ziga qo'yilsa, u ro'yxatidagi birinchisini, ko'pincha eng kichigini beradi. Videoning ovozi telefondagidek kamera ruxsati bilan yoziladi, mikrofon alohida rad etilgan bo'lsa yozilmaydi.
- **Budilnik:** uxlayotgan kompyuterni uyg'otmaydi.
- **Maxfiy ekran** (skrinshotdan yashirish) taklif qilinmaydi, kompozitorda bunday imkoniyat yo'q.
- **Do'kon:** `https://bek-family.github.io/store`, har bir paket imzosi ochiq kalit bilan tekshiriladi.

## Litsenziya

`cosmic-comp` va portal alohida dastur bo'lib ishga tushadi, `bek-*` crate'lar ularga link qilinmaydi. Ularning belgilangan commit'dagi manbasi va patch'lar `.deb` ichida, `/usr/share/doc/bek-desktop/sources` da. Mavzu generatori (`vendor/theme`, MPL) paketga kirmaydi, faqat uning natijasi kiradi.
