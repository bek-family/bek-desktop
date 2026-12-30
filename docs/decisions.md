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

**Patch:** portal o'zini D-Bus'da `org.freedesktop.impl.portal.desktop.cosmic` deb ataydi. Shu nomda qolsa, bizning paket haqiqiy COSMIC paketi bilan bitta faylni talashadi. `vendor/patches/xdg-desktop-portal-cosmic/0001-a-name-of-its-own.patch` nomni `….desktop.bek` ga almashtiradi. Patch bitta qator, boshqa patch yo'q.

### Oyna ramkalari

**Javob:** mos keladi, patch kerak emas. Sarlavha foni, burchak radiusi va faol oyna chizig'i Bek tokenlaridan yasalgan mavzudan (`vendor/theme` generatori) olinadi, yorug' mavzu va aksent darhol almashadi. Fayl tanlash va ekran ulashish oynalari ham shu mavzuda.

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

## Sessiya

- `cosmic-comp` yangi oynani monitorning 2/3 qismigacha kichraytiradi, telefon ilovasi unda kesilib qoladi. Oyna chiqish paytida eng katta o'lchamini o'zi aytadi, chiqqach bu cheklovni olib tashlaydi.
- `cargo xtask nested` kompozitorga buyruq bermaydi: buyruq bilan ishga tushsa, u "kiosk" rejimiga o'tadi va hamma yorliqni o'chiradi. Ekran nomlari alohida runtime papkadan topiladi.
- `bek-shell` va `bek-lock` alohida systemd xizmatlari, `Restart=always`. Bittasi yiqilsa, oynalar joyida qoladi.
- Ikkinchi `bek-shell` ishga tushsa, darhol tugaydi, ikkita panel chiqmaydi.
- Parol alohida, darhol tugaydigan jarayonda tekshiriladi. Qulf jarayoni o'ldirilsa, ekran qulflangan qoladi va qulf qayta ochiladi.
- Bek'dan chiqish `systemctl --user stop bek-session.target` orqali.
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
