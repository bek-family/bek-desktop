# Sinov hisoboti

Uch holat ishlatiladi: **sinaldi** (qayerda), **sinalmadi** (nega), **ishlamaydi**.

## Sinov joylari

- **Nested (sway):** Ubuntu 26.04 chroot, ekransiz `sway`, dasturiy chizish. Avtomatik qismi `cargo xtask test`: 33 ta rasm golden bilan solishtiriladi.
- **Nested (cosmic):** o'sha chroot, haqiqiy `cosmic-comp` va portal Xvfb oynasida, dasturiy chizish.
- **VM:** QEMU, KVM'siz, Ubuntu 26.04, GDM, GNOME 50 va haqiqiy `.deb`. `cosmic-comp` to'g'ridan-to'g'ri KMS'da, bitta monitor, 3D tezlatishsiz.
- **Chroot:** toza Ubuntu 26.04, paket o'rnatilishidan oldingi, keyingi va `purge` dan keyingi hamma fayl solishtirilgan.

## Qabul mezonlari

| Mezon | Holat |
| --- | --- |
| `.deb` toza Ubuntu 26.04'ga o'rnatiladi | Sinaldi (chroot, VM). Tizim fayllaridan faqat ikkita umumiy kesh (`mimeinfo.cache`, `icon-theme.cache`) yangilanadi |
| O'chirilgach bizning fayl qolmaydi, uy papkasi joyida | Sinaldi (chroot): `purge` dan keyin tizim baytma-bayt avvalgidek |
| Bek sessiyasiga kirish, chiqish, qayta kirish | Sinaldi (VM, GDM orqali). Jarayon ham, bizning o'zgaruvchi ham qolmaydi, GDM to'satdan to'xtatilganda ham |
| Chiqib darhol qayta kirish | Sinaldi (VM): chiqishda qolgan dastur portalni so'rab qo'ygan holatda ham portal 10 ms ichida javob beradi (3 marta). 0.2.0 da haqiqiy kompyuterda dasturlar 25–50 soniya kechikib ochilgan edi |
| Chiqib GNOME'ga kirish | Sinaldi (VM): GNOME ochildi, sozlamalari o'zgarmagan, muhitida Bek'ning o'zgaruvchisi yo'q. Paket `purge` qilingandan keyin ham ochildi |
| Bek ilovalar | Qisman sinaldi, pastdagi jadvalda |
| 8-bo'limdagi native ilovalar | Qisman sinaldi, pastdagi jadvalda |
| Matn clipboard va drag-and-drop bilan ikki tomonga | Sinaldi (sway, GTK 4 dasturi va `wl-clipboard` bilan) |
| Rasm va fayl drag-and-drop | Ichkariga: sinalmadi, faylni faqat Chittak oladi, u hisob so'raydi. Tashqariga: sinaldi (VM), Bek Fayllardan Nautilus'ga; Rasmlar va boshqa ilovalarda hali yo'q |
| `bek-shell` o'ldirilsa, oynalar joyida | Sinaldi (sway, VM) |
| `bek-lock` o'ldirilsa, ekran qulf qoladi | Sinaldi (sway, VM): ekran bo'sh kulrang bo'lib turadi, qulf bir soniyadan keyin qaytadi |
| Ikki monitor, 100/125/150 % | Sinaldi (sway): panel, launcher, qulf har monitorda, matn tiniq. `cosmic-comp` da ikkinchi monitorni ulash, uzish, panel va qulf sinaldi (VM, 100 %) |
| 200 % | Chizish tezligi o'lchandi, oynada ko'rilmadi |
| Tinch holatda CPU < 1 % | Sinaldi (sway, release): 15 soniyada `bek-shell` 0, `bek-lock` 0, Eslatmalar 20 ms (0,1 %), Sozlamalar 0 |
| Scroll kadri 16 ms / 8 ms | Sinaldi (release): 4K'da 3,2 ms, 95 % kadr 4,4 ms ichida |
| Ilova keshdan 300 ms ichida | Sinaldi (sway, release): buyruqdan birinchi sahifagacha 31–68 ms. Birinchi marta, keshsiz, 2 soniyacha |
| `oʻ`, `gʻ` kiritish | Sinaldi (sway, virtual klaviatura bilan) |
| Layout almashtirish | Sinaldi (cosmic): `Super+Space` bilan `EN → UZ`, paneldagi yozuv almashdi |
| Ubuntu yorliqlari | Sinaldi (VM, QEMU klaviaturasi): yarim va chorak ekran, katta qilish, yashirish, ish stolini ko'rsatish, bitta dastur oynalari, oyna menyusi, buyruq bajarish, ish stollari, `Super+1…9`, skrinshotlar, qulf, quvvat, terminal, o'z buyrug'ini qo'shish va o'chirish. Soha rasmi ikki monitorda, quvvat tugmasi (ACPI) sessiyada va qulfda ham sinaldi. Klaviaturadagi boshqa maxsus tugmalar (`XF86…`) sinalmadi |
| Dock | Sinaldi (VM, bitta va ikki monitor): oyna ostida yashirinadi, pastki chetda chiqadi, menyusi, GNOME'dan ko'chishi. Sway'da oyna joyi aytilmaydi, dock doim ustida turadi |
| `Super+V` | Sinaldi (VM): matn, rasm, parol olinmasligi, Ptyxis va GNOME Text Editor'ga joylash, rus tilida yozib turganda, nusxalagan dastur yopilganda. Mahkamlangani keyingi sessiyada: faqat unit test |
| O'zi o'rnatgan dasturlar | Sinaldi (VM): fayldan o'rnatilgan `.deb`, unga bog'liq paket, snap va uy papkasidagi AppImage ro'yxatda chiqdi va o'chdi, parol rad etilganda hech narsa o'zgarmadi. Flatpak: sinalmadi |
| Paneldagi CPU, GPU, RAM, Swap | Sinaldi (sway 2560 va 1080 px, VM), Sozlamalardan o'chirib-yoqildi. Qobiq 20 soniyada o'lchanadigan protsessor vaqti olmadi. NVIDIA soni haqiqiy kartada o'qildi, AMD: faqat unit test |
| Harakat | Kadr narxi o'lchandi (release, 2560 px dock): o'rtacha 0,7 ms, eng ko'pi 1,8 ms. VM 60 Hz da silliq. Haqiqiy 240 Hz monitorda ko'rilmadi |
| Interfeys uch tilda | Sinaldi (goldenlar). Portal oynalari COSMIC tarjimasida, o'zbekchasi chala |
| `cargo xtask check`, `cargo deny check` | Toza. `bek-sdk` ning `desktop` branch'ida `cargo xtask check` ham toza |
| `bek-os` goldenlari | Sinaldi (QEMU): `desktop` branch'i bilan 72 ta ekran asl SDK chizganidek. Ulashda `Viewport` ga `hover: false` qo'shiladi |

## Qismlar bo'yicha

| Qism | Sinaldi | Sinalmadi |
| --- | --- | --- |
| `bek-run` | klaviatura, tahrir, clipboard, sichqoncha, kesh, bitta nusxa, yiqilgan va osilib qolgan ilova, "Qayta ochish", `--wake`, ekran o'quvchi (AT-SPI daraxti) | IME, Orca'ning o'zi |
| Ovoz va kamera | musiqa (ovoz chiqdi, MPRIS bor), video, mikrofon, kamera ko'rinishi, surat, ovozli video. Kamera soxta PipeWire manbasi edi | haqiqiy veb-kamera (VM'da `vivid` bilan sinaldi), qo'ng'iroq (`rtc`) |
| `bek-shell` | panel, launcher, Alt+Tab, ish stollari, kattalashtirish, bildirishnoma, markaz, tray, tezkor sozlamalar, OSD, budilnik, ulashish, skrinshot (ekran, oyna, joy). NetworkManager, BlueZ, UPower soxta xizmat edi | haqiqiy Wi-Fi (VM'da `mac80211_hwsim` va haqiqiy NetworkManager bilan sinaldi: noto'g'ri va to'g'ri parol) va Bluetooth |
| Polkit | noto'g'ri parol rad etildi | to'g'ri parol bilan `pkexec` |
| `bek-settings` | 14 sahifa, mavzu va aksent darhol almashadi, 15 soniyada qaytish, do'kondan o'rnatish va ochish | asosiy monitor, do'kondan yangilash |
| `bek-lock` | noto'g'ri va to'g'ri parol (VM klaviaturasi bilan ham), 1 daqiqa bo'sh turganda qulf, 20 soniyadan keyin ekran o'chishi, logind buyrug'i, uyqu signali | uyqudan uyg'onganda ekran (VM'da uyqudan oldin qulflandi, lekin virtual karta ekranni GNOME'da ham qaytarmadi), qopqoq, video paytida qulflanmaslik |
| Ramka va mavzu | sarlavha va tugmalar Bek ko'rinishida, faol oyna hoshiyasiz (cosmic, VM) | |
| Portal | `color-scheme` va aksent, skrinshot ruxsati, fayl tanlash oynasi, ekran ulashish oynasi va uning ko'rinishi (cosmic) | (tanlangan ekran Firefox'ga yetib bordi: VM, 1080p, sekundiga 30 kadr) |
| Bek Fayllar | tashqaridan berilgan rasm, matn, qo'shiq va boshqa papkadagi fayl ochildi | |
| Ilovalar | 11 tasi ham ochildi. Eslatmalar, Kamera, Musiqa, Rasmlar, Soat va Fayllarning asosiy ishi ko'rildi | Kalkulyator, Taqvim, Kontaktlar, Vazifalar va Chittak'ning asosiy ishi |

## Native ilovalar (nested cosmic)

| Ilova | Ko'rilgani | Sinalmadi |
| --- | --- | --- |
| Firefox 162 | ochildi, Wayland'da | video, Meet, bildirishnoma. Snap emas, Mozilla arxivi sinaldi |
| Chrome | ochildi, parol omborini `gnome-keyring` dan so'radi | Meet, fayl yuklash |
| VS Code | ochildi, parol omborini `gnome-keyring` dan so'radi | terminal, GitHub login, kasr masshtab |
| LibreOffice Writer | ochildi, ikkinchi oynasi ustida turdi | fayl dialogi, chop etish |
| OBS | ochildi, tray belgisi chiqdi | ekran yozish |
| Telegram | ochildi. Tray belgisini hisobga kirmaguncha so'ramaydi | qo'ng'iroq, tray |
| Nautilus | VM'da ochildi | Bek Fayllar bilan drag-and-drop, disk ulash |
| Karvon Studio | VM'da ochildi | ishlash |
| JetBrains, Steam | | umuman ochilmadi: hisob, litsenziya yoki 3D karta kerak |

## Ma'lum kuzatuvlar

- Kamerada olingan ilk videolardan ikkitasi bo'sh chiqdi (615 bayt), keyingi 20 dan ortig'i butun. Sababi aniqlanmadi. Hozir rasmsiz video saqlanmaydi va log'ga yoziladi.
- `cosmic-comp` VM'da ikkinchi monitor ulanganda ba'zan Mesa'ning dasturiy chizishi (`llvmpipe`) ichida yiqiladi (SIGSEGV): yangi monitorning birinchi kadrini bo'yashda. Dockning xira foni bilan 51 ulashda 2 marta, fonsiz (bitta panel) 59 ulashda 0. Stekda faqat Mesa bor, videokarta drayveri bilan bu yo'l ishlatilmaydi. Haqiqiy kartada monitor uzib-ulash sinalmadi.
- NVIDIA (RTX 5060, 595.112): kompozitor GNOME ichidagi oynada chizdi, Chrome'ning WebGL'i ham. To'g'ridan-to'g'ri monitorga chiqarish sinalmadi.
- `cargo xtask nested` ning o'zi Xvfb oynasida ishga tushirildi: panel, ilovalar va alohida sozlama papkasi joyida.
- `cargo xtask vm` ning o'zi ishga tushirilmadi: u oynali QEMU va KVM kutadi. VM sinovi alohida skript bilan qilindi.

## Sizning kompyuteringizda tekshiriladigan ro'yxat

- [ ] O'rnatish, GDM'da "Bek" ni tanlash, kirish, chiqish, keyin GNOME'ga kirish: GNOME mavzusi va sozlamalari avvalgidek.
- [ ] NVIDIA: miltillash yo'q, tashqi monitor ishlaydi, video silliq.
- [ ] 240 Hz: birinchi kirishda ikkala monitor 240 Hz ga o'tadi (Sozlamalar → Ekranlar), dock va scroll silliq.
- [ ] Monitorni uzib-ulash, noutbuk qopqog'ini yopish.
- [ ] Uyqu va uyg'onish: uyg'onganda birinchi bo'lib qulf ko'rinadi.
- [ ] Bluetooth quloqchin: ulash, ovoz chiqishini tanlash.
- [ ] Wi-Fi: parolli va korporativ tarmoq.
- [ ] Veb-kamera va mikrofon: Bek Kamera, Chittak qo'ng'irog'i.
- [ ] Firefox va Chrome: video, fayl yuklash, Google Meet'da ekran ulashish. Chrome parolni saqlaydi.
- [ ] VS Code: 125 % da tiniqlik, GitHub login qayta ishga tushgandan keyin saqlanadi.
- [ ] Karvon Studio, JetBrains IDE: menyular joyida, layout almashadi.
- [ ] Telegram: tray, clipboard'dan rasm, qo'ng'iroq.
- [ ] LibreOffice: fayl dialogi, chop etish. OBS: ekran va oyna yozish.
- [ ] Steam va bitta 3D o'yin: to'liq ekran, sichqoncha tutilishi. Video va o'yin paytida ekran qulflanmaydi.
- [ ] `sudo apt purge bek-desktop` dan keyin GNOME avvalgidek ishlaydi.
