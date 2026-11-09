# OctopusOn GEO-SEO Platform kılavuzu

GEO-SEO Platform, OctopusOn SEO'nun hepsi bir arada SEO ve GEO (yapay zekâ yanıtlarında görünürlük) programıdır. Tek yerde şunları sunar:
- alan adı genel bakış
- anahtar kelime araştırması
- backlink'ler
- boşluk analizi
- sıralama takibi
- site denetimi
- AI görünürlüğü
- Search Console
- anlık görüntüler ve önce/sonra karşılaştırması
- yerel SEO (Google Haritalar ızgarası ve yorumlar)
- içerik brief'leri ve içerik puanı
- fırsatlar, proje paneli ve uyarılar
- beyaz etiketli raporlar

İki türlü kullanılır:
- **Masaüstü programı:** verileriniz bilgisayarınızdadır. OctopusOn SEO hesabınızı bağlarsanız projeleriniz web sürümüyle kendiliğinden eşitlenir (bkz. 14. bölüm).
- **Web sürümü (app.octopuson.com):** OctopusOn SEO hesabınızla girersiniz; verileriniz hesabınıza özel alanda saklanır.

Teknik ayrıntılar [platform.md](platform.md) dosyasındadır.

> 0.2.0 sürümüyle tüm modüller hazırdır: **Pano**, **Proje paneli**, **Alan Adı Genel Bakış**, **Anahtar Kelimeler**, **Backlink'ler**, **Boşluk Analizi**, **İçerik**, **Sıralama Takibi**, **Yerel SEO**, **Site Denetimi**, **AI Görünürlüğü**, **Search Console**, **Anlık Görüntüler**, **Raporlar**, **Kaynaklar** ve **Ayarlar**.

**Her yerde geçerli kolaylıklar (0.2.0):**
- **Tıklanabilir öğeler:** her kelimenin, alan adının ve adresin yanında bir menü vardır. Buradan alan adına, kelimeye ya da backlink'lere bakabilir, kelimeyi takibe ya da listeye ekleyebilir, içerik brief'i oluşturabilirsiniz.
- **Genel arama:** üst çubuktaki kutuya alan adı, adres ya da kelime yazın; doğru sayfa açılır. Projeyi kenar çubuğundaki proje adından değiştirin.
- **Tablolar:**
  - sütun seçimi tablo başına hatırlanır;
  - sayfa boyu 50, 100 ya da 500 olabilir;
  - toplam satırı gösterilir;
  - her ölçütün yanındaki **?** kısa bir açıklama verir.
- **Filtreler:** tüm satırlar yüklüyse filtreler ücretsiz, tarayıcıda çalışır. Değilse DataForSEO'nun tüm satırlarına uygulanır; fiyat önce gösterilir.
- **Pazar:** Alan Adı Genel Bakış, Anahtar Kelimeler ve Boşluk Analizi'nde başka bir ülke ve dil seçebilirsiniz; varsayılan projenin pazarıdır.
- **Zil:** üst çubuktaki zil okunmamış uyarıları sayar (bkz. 16. bölüm).

## 1. Proje oluşturun

**Pano**'da **Yeni proje**'ye basın:
- **Alan adı:** `ornek.com` gibi yazın. Adres yapıştırırsanız (`https://www.ornek.com/tr/`) alan adı otomatik alınır.
- **Ülke ve dil:** verilerin hangi pazar için getirileceğini belirler.
- **Rakipler:** her satıra bir alan adı yazın, en fazla 10.
- **Marka adları:** markanızın yazılışlarını virgülle ayırarak girin. AI görünürlüğü modülü bunları yapay zekâ yanıtlarında arar.

## 2. Veri kaynağını seçin

Ücretli veriler (DataForSEO) iki yoldan biriyle kullanılır. Bu seçim **Kaynaklar** sayfasındadır.

- **Kendi anahtarım:**
  1. DataForSEO hesabınızın API girişini ve şifresini `login:password` biçiminde girin.
  2. İstekler doğrudan DataForSEO'ya gider ve ücreti DataForSEO hesabınızdan düşer.
- **OctopusOn kredisi:**
  1. Masaüstünde **Tek tıkla bağlan**'a basın. Tarayıcıda my.octopuson.com'a girmişseniz bağlantı hemen kurulur. Web sürümü zaten hesabınızla açılır.
  2. Kredi my.octopuson.com'dan yüklenir.
- **Otomatik (varsayılan):** anahtarınız varsa onu, yoksa krediyi kullanır.

**Yapay zekâ asistanlarının anahtarları:** Kaynaklar sayfasında OpenAI (ChatGPT), Anthropic (Claude), Google Gemini ve Perplexity kartları da vardır. Bunlar yalnızca **AI Görünürlüğü** içindir ve kredisi yoktur:
- Anahtarını girdiğiniz asistan doğrudan sizin hesabınızdan sorulur; ücreti o sağlayıcı hesabınızdan düşer.
- Anahtar girmezseniz AI Görünürlüğü o asistanı DataForSEO üzerinden sorar (kendi DataForSEO anahtarınız ya da kredi).
- Claude, ChatGPT ve Gemini anahtarları **AI ile yazım** için de kullanılır.

**OpenAI uyumlu sunucu (AI yazımı için):** Brief, sayfa iyileştirme ve yorum cevaplarını OpenRouter'daki pek çok modelle ya da kendi bilgisayarınızdaki bir modelle (Ollama, LM Studio) yazdırabilirsiniz:
1. **Kaynaklar**'da **OpenAI uyumlu sunucu** kartında **OpenRouter**, **Ollama** ya da **LM Studio**'ya basın; adres dolar.
2. Modelin adını yazın ve **Kaydet**'e basın. **Modeller** düğmesi sunucunun modellerini listeler; listeden seçebilirsiniz.
3. OpenRouter için API anahtarınızı girin. Ollama ve LM Studio anahtar istemez.
4. İsterseniz milyon token fiyatlarını girin. OpenRouter her cevabın maliyetini kendisi bildirir; kendi bilgisayarınızdaki model için 0 bırakın.

İçerik ve Yerel SEO sayfalarında yazarı seçerken sunucunuz `localhost:11434 · qwen3:14b` gibi görünür. Anahtar yalnızca kaydettiğiniz adrese gönderilir; adresi değiştirirseniz anahtarı yeniden girmeniz istenir. Web sürümü yalnızca herkese açık https sunucularına bağlanır; Ollama ve LM Studio masaüstü programında çalışır. Ollama uzun metni kısaltmasın diye onu `OLLAMA_CONTEXT_LENGTH=32768` (veya üstü) ile başlatın.

**Önbellek indirimi:** Kredili kullanımda aynı soruyu kısa süre önce başka biri sorduysa (aynı site, aynı kelime ve pazar), cevap OctopusOn önbelleğinden gelir. Sağlayıcıya yeniden ödenmez; siz normal fiyatın yalnızca %30'unu ödersiniz.
- Fiyat tahmininde "Önbellekte: ≈ X kredi (Y yerine, %70 indirim)" yazar.
- Saklama süreleri: backlink'ler 1 gün, Labs verileri 1 hafta, aylık hacimler 1 ay, sıralamalar yarım gün.
- Ekranınızdaki veri hâlâ tazeyken **Yenile**'ye basarsanız cevap sağlayıcıdan taze olarak alınır.
- Bu indirimi istemezseniz **Kaynaklar**'daki **Önbellekten indirimli cevapları kullan** seçeneğini kapatın.

**Ahrefs ve Semrush:** Bu iki sağlayıcıda aboneliğiniz varsa, araştırma sayfalarının verisini onlardan da alabilirsiniz. Şimdilik yalnızca kendi anahtarınızla çalışırlar. Kredili kullanım, sağlayıcıların yazılı izni gelene kadar kapalıdır.
1. **Kaynaklar**'da Ahrefs ya da Semrush kartına API anahtarınızı girin.
   - Ahrefs için API erişimi olan bir plan gerekir (Lite ve üstü).
   - Semrush için Business planı ve API birimi gerekir.
2. Harcama sağlayıcının **API birimi** cinsindendir. Kartta **1.000 birimin fiyatı**nı planınıza göre ayarlayın; maliyetler bu fiyatla dolar olarak da gösterilir.
3. **Kalan birimi göster** ile kalan biriminizi ücretsiz görebilirsiniz.
4. **Alan Adı Genel Bakış**, **Anahtar Kelimeler**, **Backlink'ler** ve **Boşluk Analizi** (kelime boşluğu) sayfalarında pazar seçicinin yanında **DataForSEO · Ahrefs · Semrush** seçicisi çıkar. Seçim adrese yazılır ve proje başına hatırlanır.
5. Seçilen kaynağın vermediği raporlarda "Bu rapor yalnızca DataForSEO'dan gelir" yazar; tek tıkla DataForSEO'ya dönebilirsiniz.

Bilmeniz gerekenler:
- Fiyat tahmininde birim ve dolar birlikte görünür. Örneğin 100 kelimelik bir Ahrefs listesi yaklaşık 4.100 birimdir. ahrefs.com ve "ahrefs" kelimesiyle deneme ücretsizdir.
- Otorite, Ahrefs'te **Domain Rating (DR)**, Semrush'ta **Authority Score (AS)** adıyla gösterilir. Tabloların altında verinin kaynağı yazar.
- Bu veriler yalnızca bu cihazda saklanır ve web ile eşitlenmez. Anlık görüntülere, raporlara, içerik brief'lerine ve AI yazımına girmez. AI asistanları (MCP) Ahrefs verisini kullanabilir; Semrush verisi lisansı gereği asistanlara verilmez.

Kaynak kartında şunlar da var:
- **Aylık bütçe:** bütçeyi aşacak istek yapılmaz.
- **Bu ay:** o ayki harcamanız.
- **Aylık harcama:** sayfanın altındaki tablo; her kaynak ve ödeme şekli için ay ay istek sayısını ve tutarı gösterir.

## 3. Alan adına genel bakış

**Alan Adı Genel Bakış** sayfası projenin alan adını gösterir. Arama kutusuna bir rakibi yazıp **İncele**'ye basarak onun verilerine de bakabilirsiniz.

- **Verileri getir:** düğmenin yanında tahmini maliyet görünür (krediyle "≈ 16 kredi" gibi, kendi anahtarınızla dolar karşılığı).
- **Saklanan veriler:**
  - Getirilen veriler saklanır; sayfayı tekrar açmak ücretsizdir.
  - Alan adı verileri 7 gün güncel sayılır. Süre dolunca **Eski** etiketi çıkar, **Yenile** ile yeniden getirebilirsiniz.
- **Gösterilenler:**
  - organik anahtar kelime sayısı
  - aylık organik trafik ve trafik değeri
  - ücretli anahtar kelimeler
  - sıra dağılımı (1., 2–3, 4–10, 11–20, 21–100)
  - son güncellemeden bu yana yeni, yükselen, düşen ve kaybedilen kelimeler

Kaynak yoksa sayfa bunu söyler ve **Kaynaklara git** düğmesini gösterir.

Sayfanın sekmeleri:
- **Özet:**
  - Sıralama özeti.
  - **Trafik geçmişi:** son 24 ayın aylık organik trafiği ve kelime sayısı, grafik olarak.
- **Anahtar kelimeler:**
  - Alan adının sıralandığı kelimeler, en çok trafik getirenler önce. Her kelimede sıra ve değişimi, hacim, KD (zorluk), TBM, trafik, niyet ve sıralanan adres görünür.
  - Üstte, yüklenen kelimelerde en sık görülen sonuç sayfası öğeleri çıkar (AI Overview, diğer sorular, görseller…).
  - Kelime ya da adres arayabilir; sıra (ilk 3, ilk 10…), niyet ve en az hacme göre süzebilirsiniz. Arama büyük-küçük harf ve Türkçe karakter farkını gözetmez: "ayakkabi" yazınca "ayakkabı" da bulunur.
  - **CSV indir** süzülmüş satırları Excel'in açtığı biçimde kaydeder.
- **Sayfalar:** organik trafiği en yüksek sayfalar; ilk 3 ve ilk 10'daki kelime sayılarıyla.
- **Rakipler:**
  - **Organik rakipler:** aynı kelimelerde sıralanan alan adları, en çok ortak kelimesi olan önce. Wikipedia gibi her sitenin karşılaştığı büyük siteler çıkarılır. Her satırda **İncele** (o alan adına bakmak için) ve **Projeye ekle** vardır.
  - **Trafik karşılaştırması:** projede rakip varsa, alan adınızla rakiplerin aylık trafiğini yan yana gösterir.
- **Alt alan adları:** alt alan adlarının organik trafiği.

Tablolu sekmelerde **100 / 500 / 1000** satır seçilir; maliyet satır sayısıyla artar. Süzme, sıralama ve CSV indirme, getirilmiş satırlar üzerinde yapılır ve ücretsizdir.

**0.2.0 ile gelenler:**
- **Alt sekmeler:** sıra değişimleri (yeni, yükselen, düşen, kaybedilen), alt klasörler, ücretli arama (reklam metinleri ve reklam geçmişi).
- **Özet:** 24 aylık ya da tüm geçmiş, OA geçmişi, kelimelerin niyet ve SERP özelliği dağılımı, markalı ve markasız trafik, ülkelere göre trafik ve rakip konum haritası.

## 4. Anahtar kelimeler

Üstteki kutuya bir kelime yazıp **Enter**'a basın. Çok kelimeyi birden ölçmek için her satıra bir kelime yazın (en fazla 700); satır eklemek için **Shift+Enter**.

**Önerilen aramalar:** Henüz bir şey aramadıysanız sayfada araştırmaya değer en fazla 10 kısa arama görünür. Biri tıklanınca o kelime incelenir. Öneriler ücretsizdir ve projenizin elindeki verilerden gelir:
- **İlk 3'e yakın / 1. sayfaya yakın:** Search Console'da 4–6. ya da 11–20. sırada olduğunuz kısa aramalar.
- **"… aramanızda geçiyor":** Search Console aramalarınızın en az üçünde geçen iki kelime (örneğin "koşu ayakkabısı").
- **Sitenizdeki bir sayfa:** son site denetiminde en çok iç bağlantı alan sayfalarınızın kısa başlıkları. İletişim, sepet gibi her sitede olan sayfalar atlanır.

Markanızı ya da rakiplerinizi içeren aramalar önerilmez. Search Console bağlı değilse ya da site denetimi yoksa sayfa bunu söyler ve oraya götüren bir düğme gösterir.

- **Genel bakış:**
  - **Tek kelimede:** aylık arama, zorluk (KD), TBM, reklam rekabeti, niyet, son 12 ayın grafiği ve değişimi.
  - **Sonuç sayfası öğeleri:** AI Overview, öne çıkan snippet, diğer sorular… İlk 10'daki sayfaların ortalama kaç atıf yapan alan adı olduğu da gösterilir.
  - **Çok kelimede:** bir tablo.
  - **Otomatik tamamlama:** altta Google ve Yandex önerileri ücretsiz gelir; birine tıklayınca o kelime incelenir.
- **Fikirler:**
  - **Eşleşen:** kelimeyi içeren aramalar.
  - **Sorular:** bunların soru biçimlileri ("nasıl", "nedir", "mı"…).
  - **İlgili:** Google'ın ilgili aramaları.
  - **Geniş fikirler:** aynı konudaki kelimeler.
  - Arama, niyet, en az hacim ve en fazla KD ile süzülür. Kelimeleri seçip bir listeye ekleyebilir, CSV indirebilirsiniz.
- **Sonuç sayfası:** Google'ın şu anki ilk 10'u ve sayfadaki öğeler; masaüstü ya da mobil.
- **Yandex Wordstat:** Türkiye ve Yandex'in güçlü olduğu ülkelerde görünür. Yandex'te kelimeyle yapılan en çok aramaları gösterir. Yandex Cloud anahtarınız (API anahtarı ve klasör kimliği) ya da krediyle çalışır; anahtar **Kaynaklar** sayfasından girilir.
- **Joker karakter:** kelimenin yerine `*` yazın (`en iyi * mama`). Program bunu **Fikirler > Eşleşen** raporunda arar; yıldızın yerine herhangi kelimeler gelebilir. Diğer raporlar joker kabul etmez.
- **Listeler:**
  - Kelimeler eklendikleri andaki sayılarıyla saklanır.
  - **İçe aktar:** her satıra bir kelime yapıştırın ya da ilk sütunu anahtar kelime olan bir CSV/TXT dosyası seçin. Başlık satırı atlanır; listede zaten olan kelimelerin sayıları korunur. Yeni kelimelerin sayıları, kelimeler **Genel bakış**'ta ölçülünce gelir.
  - **Konulara ayır**, listeyi tek bir sayfanın hedefleyebileceği kelime gruplarına böler. Ücretsizdir; Türkçe ekleri tanır ("kahvesi", "kahve" aynı köktür). Soru biçimli kelimeler genelde ayrı bir konu olur; ayrı bir rehber sayfası için iyi bir işarettir.

**0.2.0 ile gelenler:**
- **Anahtar Kelime Sihirbazı:** geniş, ifade ve tam eşleşme; sorular; kelime grupları; tüm satırlarda filtreler.
- **Kelime detayı:** 2021'den beri aylık arama, ana konu ve trafik potansiyeli, diğer ülkelerdeki aramalar.
- **SERP sekmesi:** her sonucun gücü ve 12 aylık sıra geçmişi.
- **Listeleri SERP'e göre gruplama:** 1.000 kelime için yaklaşık 0,60 $. Her grup için **İçerik brief'i oluştur** düğmesi vardır (bkz. 18. bölüm).

## 5. Backlink'ler

Üstte projenin alan adı vardır. Bir rakibin alan adını ya da tek bir sayfanın adresini yazıp **İncele**'ye basabilirsiniz.

- **Özet:**
  - **OA (Octopus Authority, 0–100):** sitenin aldığı bağlantıların gücü.
  - Backlink ve atıf yapan alan adı sayıları, dofollow oranı, kırık bağlantılar.
  - Bağlantıların ülke, alan adı uzantısı, site türü ve bağlantı türüne göre dağılımı.
  - Son 12 ayda kazanılan ve kaybedilen alan adları.
- **Backlink'ler:**
  - Bağlantı veren sayfalar, en güçlüsü önce.
  - **Canlı / Yeni / Kaybedilen / Kırık** seçilebilir. **Kırık**, artık olmayan sayfalarınıza giden bağlantılardır; bu sayfaları yönlendirerek bağlantıları geri kazanabilirsiniz.
  - "Yalnızca dofollow" ve "Her siteden bir bağlantı" ile süzülür.
- **Atıf yapan alan adları:** size bağlantı veren siteler, OA'larıyla.
- **Anchor'lar:** bağlantılarda kullanılan metinler.
- **En çok bağlantı alan sayfalar:** sitenizin bağlantı alan sayfaları. 404 veren sayfalar adresin yanında görünür.
- **Toplu OA:** yazdığınız alan adlarının (ya da projenin ve rakiplerinin) otoritesini yan yana gösterir; en fazla 1.000 alan adı.

Backlink verileri 3 gün güncel sayılır.

**0.2.0 ile gelenler:**
- **Geçmiş:** 2019'dan beri OA ve link veren alan adı eğrileri.
- **Toksik link denetimi:** her link veren site için risk puanı ve nedenleri (spam puanı, aynı ağdaki siteler, riskli uzantılar, site geneli linkler, link çiftlikleri, spam anchor'lar).
  - Her site için **Tut**, **İzle** ya da **Reddet** kararı verin.
  - **Disavow dosyası** Google'ın beklediği biçimde iner.
- **Link adayları:** rakiplere link verip size vermeyenler, kaybedilen ve kırık linkler. Her aday için durum (aday, iletişime geçildi, kazanıldı, olmadı) ve not tutulur.
- **Giden linkler:** site denetiminin bulduğu dış linkler.

## 6. Boşluk Analizi

Üstte projenin rakipleri seçili gelir. Karşılaştırmaya almak ya da çıkarmak için rakibin adına tıklayın; en fazla 5 rakip seçilir. Projede rakip yoksa önce **Alan Adı Genel Bakış**'ın **Rakipler** sekmesinden ekleyin.

- **Eksik kelimeler:** rakiplerin sıralandığı, sizin sıralanmadığınız kelimeler. Daha çok rakibin sıralandığı kelimeler önce gelir; bunlar ilk yazmanız gereken konulardır. Her rakibin sırası ayrı sütundadır. "En az … rakip" ile süzülür.
- **Ortak ve zayıf:** hem sizin hem rakiplerin sıralandığı kelimeler. Bir rakip sizden üstteyse kelime **Zayıf** işaretlenir; bu sayfaları güçlendirmek en hızlı kazançtır. "Yalnızca zayıflar" ile süzülür.
- **Backlink boşluğu:** seçtiğiniz rakiplerin hepsine bağlantı veren ama size vermeyen siteler, OA'larıyla. Bağlantı istemek için iyi adaylardır.
- **Toplu karşılaştırma ve pazar payı:**
  - Yazdığınız alan adlarının (boş bırakırsanız projenin ve rakiplerinin) aylık organik trafiği, kelime sayısı, ücretli trafiği ve OA'sı yan yana; en fazla 100 alan adı.
  - **Pazar payı:** sitelerin trafiği toplanır, her sitenin payı bu toplamdaki yüzdesidir. Pasta grafikte görünür.

Kelimeleri seçip bir listeye ekleyebilir, her tabloyu CSV olarak indirebilirsiniz.

**Maliyet:** Kelime boşlukları her rakip için ayrı bir sorgudur; tahmin hepsinin toplamını gösterir ve bütçe toplama göre denetlenir. Kelime boşlukları 7 gün, backlink boşluğu 3 gün güncel sayılır.

**0.2.0 ile gelenler:**
- **Kelime boşluğu:** Semrush'taki gruplar (ortak, eksik, zayıf, güçlü, kullanılmamış, benzersiz), CPC ve niyet filtreleri, **Takibe ekle**.
- **Sayfa boşluğu:** bir rakip sayfasının sıralanıp sizinkinin sıralanmadığı kelimeler.
- **Pazar sekmesi:** trafik payı geçmişi, kategoriler ve kategorinin öne çıkan siteleri.

## 7. Sıralama Takibi

Kelimelerinizin Google, Bing ve Yandex'te kaçıncı sırada olduğunu gün gün izler.

**Başlarken:**
1. **Kelime ekle**'ye basın. Kelimeleri her satıra bir tane yazın ya da bir anahtar kelime listesinden alın. İsterseniz etiket verin (ör. "marka", "kış kampanyası").
2. İlk eklemede **ne sıklıkla denetleneceğini** seçin: **Günlük**, **Haftalık** ya da **Elle**. Elle seçerseniz yalnızca siz **Şimdi denetle**'ye bastığınızda ödeme yapılır.
3. Anahtar Kelime Gezgini'nde kelimeleri seçip **Sıralamayı takip et**'e basarak da ekleyebilirsiniz; aylık aramalarıyla birlikte gelirler.

**Takip yerleri:** İlk yer, projenin ülkesinde Google masaüstüdür. **Yerleri yönet**'ten başka yer ekleyebilirsiniz: Bing ya da Yandex, mobil, başka bir ülke ya da bir şehir (ör. `Istanbul,Istanbul,Turkey`). Her kelime her yerde ayrı denetlenir. En fazla 10 yer ve 5.000 kelime takip edilir.

**Maliyet:**
- Bir denetim, bakılan her 10 sonuç için $0.002'dir. Varsayılan ilk 20 sonuçtur.
- "Sonradan yüklenen AI Overview'ları da al" işaretliyse Google'da kelime başına $0.002 eklenir. Sayfada AI Overview yoksa bu ücret iade edilir.
- Üstteki satır bir denetimin ve seçtiğiniz sıklıkla bir ayın tahmini tutarını gösterir; kredi kullanıyorsanız kredi olarak.
- Denetim, kaynak yoksa ya da aylık bütçe aşılacaksa hiç başlamaz.

**Ne görürsünüz:**
- **Görünürlük:** Kelimeleriniz 1. sırada olsaydı alacağınız tıklamalara göre bugünkü tahmini tıklama payınız. Aylık aramaya göre ağırlıklıdır: çok aranan bir kelimedeki yükseliş daha çok etkiler.
- **Ortalama sıra**, ilk 3 ve ilk 10'daki kelime sayısı.
- **AI Overview:** kaç kelimede AI Overview çıktığı ve kaçında sitenizin kaynak gösterildiği.
- **Hareket:** yükselen, düşen, sıralamadan çıkan kelimeler; öne çıkan snippet'i sizde olanlar; birden çok sayfanızın yarıştığı kelimeler.
- **Rakip payları:** aynı kelimelerde sizin ve rakiplerinizin görünürlüğü, bugün ve gün gün. Projede rakip yoksa en görünür beş site gösterilir.
- **Kelimeler tablosu:** sıra ve değişim, en iyi sıra, aylık arama, sıralanan sayfa, sonuç sayfasındaki işaretler (AI Overview, snippet, yarışan sayfalar) ve geçmiş. Arama, etiket, sıra aralığı ve "Yalnızca AI Overview olanlar" ile süzülür. Seçili kelimeleri etiketleyebilir, takipten çıkarabilir, CSV indirebilirsiniz.
- Bir kelimeye tıklayınca sıra geçmişi, her denetim ve son denetimdeki ilk sonuçlar açılır; sizin sonucunuz vurgulanır.

**Aylık aramalar:** Aramasını bilmediğimiz kelimeler görünürlükte 1 arama sayılır. **Aramaları getir** bunları DataForSEO'dan alır (bir istekte 700 kelimeye kadar; 30 gün saklanır).

**Planlı denetimler:**
- **Masaüstünde** program açıkken çalışır. Program kapalıyken kaçan denetim, program açıldıktan kısa süre sonra yapılır.
- **Webde** kimse oturum açık tutmasa da sunucuda çalışır.
- Son denetimler listesi her denetimin planlı mı elle mi yapıldığını, kaç kelimenin denetlendiğini, hataları ve tutarını gösterir.

**0.2.0 ile gelenler:**
- **Standart kuyruk:** zamanlanmış kontroller DataForSEO'nun standart kuyruğundan geçer ve yaklaşık %70 daha ucuzdur. Sonuçlar birkaç dakika içinde gelir; çalıştırma bu sırada "Kuyrukta" görünür. **Şimdi kontrol et** canlı kalır.
- **Yeni görünümler:**
  - **Tüm yerler** tablosu;
  - sahip olduğunuz SERP özellikleri;
  - açılış sayfaları;
  - kelime başına rakip sıraları;
  - seçtiğiniz bir günle karşılaştırma;
  - tahmini ziyaret.

## 8. Site Denetimi

Sitenizi tarar, SEO Crawler'ın 118 teknik kontrolünü çalıştırır ve sitenin yapay zekâ yanıtlarına ne kadar hazır olduğunu (GEO) ölçer.

**Başlatmak:**
1. **Sıklık** seçin: **Haftalık**, **Aylık** ya da **Elle**. Varsayılan Elle'dir.
2. **En çok taranacak adres** sayısını seçin. Görseller ve yönlendirmeler de adres sayılır.
3. **Denetimi başlat**'a basın. İlerleme sayfada ve kenar çubuğunda görünür; istediğiniz an durdurabilirsiniz.

**Nerede çalışır:**
- **Masaüstünde** tarama bilgisayarınızda yapılır, ücretsizdir; 100.000 adrese kadar.
- **Webde** tarama sunucuda yapılır, 5.000 adrese kadar.
  - Her ay ilk 1.000 adres ücretsizdir. Sonrası kredinizden düşer; sayfada 1.000 adresin kaç kredi tuttuğu yazar.
  - Krediniz biterse tarama durur ve o ana kadar taranan sayfalar raporlanır.
  - Sunucu yalnızca herkese açık sitelere bağlanır. Yerel ağ, `localhost` ya da özel adresler taranmaz; bunlar için masaüstü programını kullanın.

**IndexNow:** Site Denetimi'ndeki **IndexNow** sekmesinden Bing, Yandex ve IndexNow'a katılan diğer arama motorlarına yeni, değişen ya da kaldırılan sayfaları bildirebilirsiniz. Ücretsizdir; Google IndexNow'a katılmaz.
1. **Anahtarı kaydet**'e basın.
2. **Anahtar dosyasını indir**'e basın ve dosyayı sitenizin kök dizinine yükleyin (`https://siteniz.com/anahtar.txt`).
3. **Dosyayı kontrol et** ile sitenin dosyayı sunduğunu doğrulayın.
4. Adresleri her satıra bir tane olacak şekilde yazıp **Gönder**'e basın. Yalnızca projenin alan adı ve alt alan adlarındaki adresler gönderilir.

**Tarayıcı kimliği:** Denetim, OctopusOn tarayıcısı olarak (`octopusSEO-Spider`) gelir ve robots.txt'e uyar. Başka sitelere, CSS ve JavaScript dosyalarına gitmez. JavaScript çalıştırmaz.

**Raporda neler var:**
- **Sağlık** (0–100): teknik SEO sağlığı.
- **GEO hazırlığı** (0–100): sitenin AI yanıtlarına hazırlığı. Her ikisinde de bir önceki denetime göre değişim gösterilir.
- **GEO işaretleri:**
  - AI arama botları (OAI-SearchBot, PerplexityBot, Claude-SearchBot …) ve AI asistanları (ChatGPT-User …) robots.txt'te engelli mi?
  - llms.txt var mı?
  - Sayfalar alıntılanabiliyor mu (nosnippet, kısa max-snippet)?
  - Yapılandırılmış veri ne kadar sayfada var? Organization ve WebSite şeması var mı?
  - İçerikli sayfalarda soru biçiminde başlık var mı? Sayfalarda yeterli içerik var mı?

  Her işaretin örnek sayfaları açılabilir. Yanında tüm AI botları robots.txt kararıyla ve bulunan şema türleri listelenir.
- **Sorunlar:**
  - Sorun, uyarı ve fırsat olarak ayrılır; kategoriye göre gruplanır.
  - Bir kontrolün yanında bir önceki denetime göre artış ya da azalış görünür. "Düzeltilenleri de göster" ile artık bulunmayanları da görürsünüz.
  - Bir kontrole tıklayınca ne anlama geldiği, nasıl düzeltileceği ve bulunduğu adresler (100'erli sayfalar) açılır.
- **Eski denetimler:** "Denetim" listesinden açılabilir ya da silinebilir. Silinen denetimin taraması da silinir.

Kontrollerin açıklamaları Türkçe ve İngilizce'dir; Almanca ve İspanyolca arayüzde İngilizce görünür.

**0.2.0 ile gelenler:** yeni sekmeler İç linkler (yetim sayfalar, link derinliği, iç PageRank), Sayfa gezgini, Hreflang, Core Web Vitals ve Gelişim. Ayrıca **Tüm bulgular (CSV)** dosyası iner.
- **Core Web Vitals:** Google API anahtarınızla (Kaynaklar → Google PageSpeed & CrUX) çalışır ve ücretsizdir. Gerçek Chrome kullanıcılarının LCP, INP ve CLS değerleri telefon ve masaüstü için ayrı gösterilir, 25 haftalık geçmişiyle. 10 sayfaya kadar PageSpeed puanı da alınır.

## 9. AI Görünürlüğü

Müşterilerinizin yapay zekâ asistanlarına sorabileceği soruları ChatGPT, Claude, Gemini, Perplexity ve Google AI Mode'a sorar. Her yanıtta markanızın anılıp anılmadığını, sitenizin kaynak gösterilip gösterilmediğini ve rakiplere karşı payınızı ölçer.

**Başlamak:**
1. **Soru ekle**'ye basın ve her satıra bir soru yazın (en çok 500 karakter; projede en çok 200 soru). İsterseniz etiket ekleyin.
   - **Öneriler** markanızdan ve Sıralama Takibi'ndeki en çok aranan kelimelerinizden hazırlanır; basınca listeye eklenir. Öneriler ücretsizdir.
   - İlk sorularda ne sıklıkla sorulacağını seçersiniz: **Haftalık**, **Aylık** ya da **Elle** (varsayılan).
2. Sorulacak **asistanları** seçin. Her asistanın yanında nasıl sorulacağı yazar: **kendi anahtarınız**, **DataForSEO**, **kredi** ya da **kullanılamıyor**.
3. **Markalar ve modeller** ile rakip markaları girin: alan adı ve yanıtlarda geçebilecek adları (virgülle; en çok 10 rakip). Boş bırakırsanız projenin rakipleri kullanılır. Aynı pencerede her asistanın modelini değiştirebilirsiniz.
4. **Şimdi sor**'a basın. Her soru seçili her asistana bir kez sorulur; asistanlar aynı anda sorulur. İlerleme sayfada ve kenar çubuğunda görünür.

**Ücret:** Sayfa bir ölçümün ve bir aylık planın tahmini tutarını gösterir (kredide kredi olarak). Yanıtlar her seferinde yeniden sorulur; aylık bütçe aşılmaz.
- Bir asistanın yanıtı alınamazsa hata kaydedilir ve ölçüm sürer.
- Anahtar reddedilir, kredi ya da bütçe biterse yalnızca o asistan durur.

**Raporda neler var:**
- **Anılma oranı:** markanızın geçtiği yanıtların payı.
- **Kaynak gösterilme:** sitenizi kaynak gösteren yanıtların payı.
- **Ses payı:** yanıtlardaki tüm marka anılmaları içinde sizin payınız.
- **Ortalama sıra:** yanıtta adı geçen markalar arasında kaçıncı geçtiğiniz.
- **Ton:** markanızın geçtiği cümlelerin tonu (olumlu, nötr, olumsuz; sözlük tabanlı).
- **Asistanlara göre** anılma oranı ve ölçümden ölçüme değişim grafiği (30, 90 ya da 180 gün).
- **Ses payı ve kaynaklar:** markaların payları, yanıtların en çok kaynak gösterdiği alan adları ve kaynak gösterilen sayfalarınız.
- **Sorular:** her sorunun her asistandaki son yanıtı. Hücreler sitenizin kaynak gösterildiğini, yalnızca anıldığınızı (sıranızla), anılmadığınızı ya da yanıt alınamadığını gösterir. Bir hücreye basınca yanıtın tamamı açılır: markalar renkli işaretlenir, adı geçen markalar ve kaynaklar listelenir, önceki yanıtlar tarihe göre seçilebilir. Tablo CSV olarak indirilebilir.
- **Son ölçümler:** planlı mı elle mi yapıldığı, yanıt ve hata sayısı, tutar.

**LLM Mentions:** DataForSEO'nun yapay zekâ yanıtları veritabanında (Google AI Overview ve ChatGPT) alan adınızın geçtiği yanıtlar. Ücretlidir; **Verileri getir**'e basınca alınır ve 7 gün saklanır.
- **Özet:** anılma sayısı, AI arama hacmi, platformlar ve birlikte kaynak gösterilen alan adları.
- **Sorular:** alan adınızın geçtiği sorular, AI arama hacmine göre (100, 500 ya da 1.000 satır).
- **Rakiplerle:** sizin ve en çok 4 rakibin anılma sayısı ve AI arama hacmi yan yana.

**Planlı ölçümler** Sıralama Takibi'ndeki gibi çalışır: masaüstünde program açıkken, webde sunucuda.

**0.2.0 ile gelenler:**
- Geçmiş grafiğinde **Anılma**, **Alıntılanma** ve **Markaların ses payı** arasında geçiş yapılır. Ses payı, sizi ve en çok anılan rakipleri çalıştırma çalıştırma gösterir.
- **En çok alıntılanan sayfalar** listesi, hangi sitenin hangi sayfasının yanıtlarda kaynak gösterildiğini söyler.

## 10. Search Console

Projenin Search Console verilerini ve isterseniz Google Analytics 4 organik trafiğini okur; bunları Sıralama Takibi ve Site Denetimi ile birleştirir. Google verileri ücretsizdir, kredi kullanmaz.

**Google'a bağlanmak:**
- **Masaüstünde:**
  1. Program yerleşik bir Google istemcisiyle gelmiyorsa Google Cloud Console'da "Masaüstü uygulaması" türünde bir OAuth istemcisi oluşturun. Search Console API ile Google Analytics Data ve Admin API'lerini açın.
  2. İstemci kimliğini ve gizli anahtarını sayfadaki forma girin. Gizli anahtar sistemin anahtar zincirinde saklanır.
  3. **Google'a bağlan**'a basın; tarayıcıda Google izin sayfası açılır. Analytics'i de bağlamak için kutuyu işaretli bırakın.
- **Webde:** **Google'a bağlan**'a basın; Google izin sayfasına gidip geri dönersiniz. Sunucunun Google istemcisi yönetici tarafından kurulmuş olmalıdır.
- Yalnızca okuma izni istenir. **Bağlantıyı kes** Google iznini geri alır.

**Mülkü seçmek:**
1. **Search Console mülkü** listesinden projenin mülkünü seçin; alan adınızı kapsayan mülk "önerilen" diye işaretlidir.
2. İsterseniz **Google Analytics 4 mülkü**nü seçin ve **Kaydet**'e basın.
3. **Dönem** (7, 28, 90 ya da 180 gün) ve **Sıklık** (günlük, haftalık ya da elle; varsayılan haftalık) seçin.
4. **Şimdi güncelle**'ye basın. Seçili dönem (üç gün öncesine kadar, Google'ın kesinleşmiş verisi) ve bir önceki aynı uzunluktaki dönem okunur.

**Raporda neler var:**
- **Tıklama, gösterim, TO ve ortalama sıra:** önceki döneme göre değişimiyle. Analytics bağlıysa organik oturum ve önemli etkinlikler de görünür.
- **Günlük performans:** bu dönemin tıklama ve gösterimleri; kesikli çizgi önceki dönemin aynı günleri.
- **Diğer modüllerle:**
  - takip ettiğiniz kelimelerden kaçının Search Console'da göründüğü;
  - tıklama alan sayfalardan kaçının son site denetiminde hatalı, yönlendirmeli ya da dizine kapalı çıktığı;
  - kaç sorguda birden fazla sayfanızın yarıştığı.
- **Cihaz ve ülke** dağılımı.
- **Google Discover ve Google Haberler:** siteniz bunlarda görünüyorsa tıklama, gösterim ve TO, günlük grafik ve sayfa listesi ayrı bölümlerde gelir. Bunlarda sorgu ve sıra yoktur.
- **Sorgular:** tıklamaya göre ilk 500 sorgu.
  - **İlk sıralara yakın:** ortalama sırası 4–20 arasında ve yeterli gösterimi olan sorgular.
  - **Düşük TO:** sırasının genelde aldığı tıklama oranının yarısından azını alan sorgular.
  - Uyarı simgesi sorguda birden fazla sayfanın gösterildiğini belirtir; sorguya basınca sayfaları açılır.
  - Seçtiğiniz sorguları **Sıralamayı takip et** ile Sıralama Takibi'ne ekleyebilirsiniz.
- **Sayfalar:** tıklamaya göre ilk 500 sayfa; Analytics bağlıysa organik oturum, önemli etkinlik ve gelir; denetim yapıldıysa sayfanın son denetimdeki durumu.
- **Aynı sorguda yarışan sayfalar:** birden fazla sayfanızın gösterildiği sorgular.
- Sorgular ve sayfalar CSV olarak indirilebilir.

**Planlı güncellemeler** masaüstünde program açıkken, webde sunucuda çalışır.

**0.2.0 ile gelenler:**
- **Dönem:** 14 ve 240 gün de seçilebilir. Önceki dönemle ya da (90 güne kadar) geçen yılın aynı günleriyle karşılaştırılır.
- **Marka ayrımı:** marka adlarınızı içeren sorgular ayrılır; listeyi markalı ya da markasız süzebilirsiniz.
- **Listeler ve dışa aktarma:** listeler 5.000 satırdır; **Tümünü dışa aktar** tüm sorguları, sayfaları ve sorgu-sayfa çiftlerini indirir.

## 11. Anlık Görüntüler

Projenin tüm durumunu bir anda kaydeder. İki görüntüyü karşılaştırıp başlangıçtan bugüne neyin değiştiğini gösterir; yazılı özet ve beyaz etiketli önce/sonra raporu hazırlar.

**Ne kaydedilir:**
- **Ücretli kısımlar** (DataForSEO; kendi anahtarınızla ya da krediyle):
  - organik trafik, trafik değeri ve kelime sayısı;
  - ilk 1.000 sıralanan kelime ve ilk 100 sayfa;
  - backlink özeti (OA, backlink, link veren alan adı) ve ilk 1.000 link veren alan adı;
  - seçtiğiniz rakiplerin alan adı ve backlink özeti.
- **Ücretsiz kısımlar** (modüllerin mevcut verileri):
  - sıralama takibi;
  - son site denetimi;
  - AI görünürlüğü;
  - Search Console ve Analytics.

**Fiyat:** bir görüntü proje alan adı için yaklaşık 0,25 $ liste fiyatıdır (krediyle yaklaşık 0,34 $). Seçtiğiniz her rakip yaklaşık 0,05 $ ekler. Alan adı ya da backlink sayfasında taze bir cevap varsa o kullanılır ve ücret çıkmaz; ortak önbellekte varsa indirimli gelir. Fiyat her zaman almadan önce gösterilir. Kaynak yoksa ya da bütçe dolduysa ücretsiz kısımlar yine kaydedilir ve görüntü "Eksik" olur.

**Kullanım:**
1. **Otomatik alma** satırından **Aylık**, **Haftalık** ya da **Elle**'yi seçin; **Görüntüye giren rakipler**'den istediğiniz rakipleri işaretleyin.
2. **Anlık görüntü al**'a basın. İsterseniz bir ad verin (örn. "Başlangıç"). İlk görüntüde **Her ay otomatik al** işaretlidir: bundan sonra her ay aynı kısımlar alınır ve ücreti ödenir. İstemezseniz işareti kaldırın; sonradan **Elle**'ye de çevirebilirsiniz.
3. İlk görüntü **Başlangıç** olur. İkinci görüntüden sonra **Önce / sonra** paneli açılır: varsayılan karşılaştırma Başlangıç → son görüntüdür; iki seçim kutusuyla istediğiniz iki görüntüyü seçebilirsiniz.

**Önce / sonra sekmeleri:**
- **Özet:** yazılı özet (iyi gelişmeler önce, sonra dikkat edilecekler) ve rakam kartları; altta tüm ölçütlerin önce, sonra ve değişimi.
- **Kelimeler:** ilk 10'a giren ve çıkan, yeni sıralanan, kaybolan, yükselen ve düşen kelimeler.
- **Sayfalar:** trafiği en çok artan ve azalan sayfalar.
- **Backlink'ler:** OA ve backlink rakamları; yeni link veren ve linki kaybolan alan adları.
- **Sıralama:** takip edilen kelimelerin sıra değişimi.
- **Denetim:** düzelen, yeni çıkan, azalan ve artan sorunlar.
- **AI:** markanın yeni anıldığı ve artık anılmadığı yanıtlar; ses payı.
- **Rakipler:** siz ve seçili rakipler yan yana.

**Paylaşmak:** **Excel'e aktar** karşılaştırmayı çalışma kitabı olarak indirir. **Rapor olarak gönder**, iki önce/sonra bölümüyle yeni bir rapor açar; webde gönderim **Her görüntüden sonra** seçili gelir (bkz. 12. bölüm). Pano'daki proje kartında başlangıçtan beri trafik, kelime ve OA değişimi görünür.

**0.2.0 ile gelenler:**
- Görüntüler artık **yerel SEO** ızgarasını ve **toksik link denetimini** de kaydeder. Karşılaştırmada yeni bir **Yerel SEO** sekmesi açılır: haritadaki kelimelerin ses payı ve ortalama sırası, önce ve sonra.
- **Backlink'ler** sekmesi yeni çıkan ve temizlenen riskli siteleri gösterir.

## 12. Raporlar

Müşterilerinize ajansınızın markasıyla rapor hazırlar. Raporlar modüllerin mevcut verilerinden hazırlanır; veri kaynağına ücret ödenmez.

**Marka (beyaz etiket):** **Marka** düğmesiyle şirket adınızı, logonuzu (PNG, JPEG, WebP ya da SVG; en çok 300 KB), vurgu renginizi, web sitenizi ve alt bilgi satırını girin. İsterseniz "OctopusOn SEO ile hazırlandı" yazısını gizleyin. Marka tüm projelerin raporlarında görünür.

**Rapor oluşturmak:**
1. **Yeni rapor**'a basın; raporun adını, dilini (Türkçe, English, Deutsch, Español) ve dönemini (7, 28 ya da 90 gün) seçin. Rapor, arayüzün dilinden bağımsız olarak kendi dilinde yazılır.
2. **Tasarım**'ı seçin:
   - **Beyaz** (varsayılan): ferah, beyaz kapak.
   - **Derin Deniz:** programın lacivert-turkuaz kapağı.
   - **Kurumsal:** kapak marka renginizde.
   - **Zarif:** krem kapak, serif başlıklar.

   Her raporun ilk sayfası bir kapaktır: logonuz ya da şirket adınız, raporun adı, proje ve dönem, öne çıkan dört rakam ve içindekiler. Ardından bölümler numaralı olarak gelir. Vurgu rengini **Marka**'dan değiştirebilirsiniz.

   **Özelleştir** (isteğe bağlı) ile yalnızca bu raporun renklerini değiştirebilirsiniz:
   - vurgu rengi (bölüm numaraları, içindekiler, grafikler);
   - ikinci renk;
   - kapak rengi;
   - başlık rengi;
   - tablo başlığı.

   Değiştirmedikleriniz tasarımın renginde kalır; yazı renkleri okunacak şekilde kendiliğinden ayarlanır. Pencerenin sağındaki **Canlı önizleme** raporu kaydetmeden önce gösterir.
3. Bölümleri işaretleyin ve oklarla sıralayın:
   - **Özet:** her modülün en önemli iki rakamı.
   - **Sıralamalar:** görünürlük ve değişimi, ortalama sıra, eğilim grafiği, en çok aranan 25 takip edilen kelime.
   - **Rakipler:** rakiplere karşı görünürlük payı.
   - **Search Console:** tıklama, gösterim, TO ve sıra (önceki döneme göre), organik oturum, günlük grafik, en iyi sorgular ve sayfalar.
   - **Site denetimi:** sağlık ve GEO hazırlığı (bir önceki denetime göre) ve öne çıkan sorunlar.
   - **AI görünürlüğü:** anılma ve kaynak gösterilme oranı, ses payı, asistanlara göre anılma.
   - **Backlink'ler:** saklanan backlink ve alan adı özetinden; rapor için veri satın alınmaz.
   - **Önce / sonra: başlangıçtan bugüne:** ilk anlık görüntü ile en sonuncusu; yazılı özet, rakamlar ve neyin değiştiği (bkz. 11. bölüm).
   - **Önce / sonra: son görüntüden bu yana:** son iki anlık görüntü; aylık gelişme.

   Verisi olmayan bölüm "henüz veri yok" der.
4. Sağdaki önizleme PDF'in, bağlantının ve e-postanın göstereceği sayfadır.

**İndirmek:** **PDF** (bilgisayarda Chrome, Chromium ya da Edge gerekir), **Excel** (her tablo ayrı sayfada) ya da **HTML**. Masaüstünde dosyanın nereye kaydedileceğini siz seçersiniz. Webde her ayın ilk PDF'leri ücretsizdir; sonrası krediden düşer.

**Yalnız webde:**
- **Salt okunur bağlantı:** **Bağlantı oluştur** ile müşteriniz raporu oturum açmadan görür; her açılışta güncel verilerle hazırlanır. Kaç kez açıldığı görünür; **Paylaşımı kaldır** bağlantıyı kapatır.
- **E-postayla gönderim:** **Haftalık**, **Aylık** ya da **Her görüntüden sonra** seçip en çok 5 alıcı girin. **Her görüntüden sonra**, projenin yeni bir anlık görüntüsü alındıkça raporu gönderir; aylık otomatik görüntüyle birlikte aylık önce/sonra e-postası olur. Rapor PDF olarak gider (bağlantı varsa e-postada o da yer alır); yanıtlar hesabınızın e-posta adresine gelir. **Şimdi gönder** hemen gönderir. Son gönderimler kartta listelenir.

**0.2.0 ile gelen bölümler:**
- **Organik arama:** Site Explorer'da alınmış özet, aylık trafik eğilimi, yükselen, düşen, yeni ve kaybedilen kelimeler.
- **Backlink geçmişi:**
  - otorite ve referans alan adlarının 12 aylık değişimi;
  - aylara göre kazanılan ve kaybedilen linkler;
  - riskli siteler ve kararlarınız;
  - link çalışmaları.
- **Rakiplerle kelime boşluğu:** grup sayıları; eksik ve zayıf kelimelerin en değerlileri.
- **Anahtar kelime listeleri:** en büyük üç listeniz ve en çok aranan kelimeleri.
- **Önce yapılacaklar:** açık fırsatlar; ne, nerede, kaç tık ve ne kadar emek.

Organik arama, backlink geçmişi, boşluk ve listeler yalnızca daha önce alınmış verileri gösterir; rapor hiçbir şey satın almaz. Bu bölümler yeni raporda işaretsiz gelir.

## 13. AI asistanları (MCP) ve komut satırı

**Program içindeki asistan:** Üst çubuktaki **Asistan** düğmesi (dar ekranlarda menü çubuğunda) açık projeyle ilgili soru sorabileceğiniz bir panel açar. Örneğin "Bu hafta neler değişti?", "Şimdi neye odaklanmalıyım?" ya da "Rakibim ne kadar trafik alıyor?" diye sorabilirsiniz. Asistan yanıtını programdaki verilerden çıkarır ve hangi verilere baktığını mesajların arasında gösterir.
- **Kim yanıtlar:** Yazım için kullandığınız yapay zekâ: kendi Claude, ChatGPT veya Gemini anahtarınız ya da OpenAI uyumlu sunucunuz (OpenRouter, Ollama, LM Studio). Birden fazlası hazırsa panelin altından seçersiniz. Kredilerle sohbet henüz yok.
- **Ücret:** Her yanıt seçtiğiniz yapay zekânın kendi ücretiyle ödenir. Yanıtın altında ne kadar tuttuğu yazar. Aylık bütçeler burada da geçerlidir.
- **Onay:** Programdaki verileri okumak ücretsizdir ve asistan bunları kendisi okur. Ücretli veri almak ya da bir şeyi değiştirmek (kelime takibe almak, hafızaya not eklemek, denetim veya sıra kontrolü başlatmak, IndexNow bildirimi) için sohbette bir onay kartı çıkar. Kartta her işlem, fiyatı ve toplam yazar. **Onayla ve devam et** dediğinizde yalnızca gösterilen fiyat kadar harcanır; **Atla** derseniz asistan onsuz devam eder.
- **Sohbetler:** Her proje en son 50 sohbetini saklar. Sohbetler yalnızca açıldıkları cihazda (masaüstü ya da web) durur ve eşitlenmez. Yanıt sürerken **Durdur** ile kesebilirsiniz.

**Dışarıdaki asistanlar:** Claude, ChatGPT, Cursor gibi MCP destekleyen bir AI asistanı projelerinizin verilerini okuyabilir ve sorularınızı bu verilerle yanıtlar. Örneğin "Bu hafta hangi kelimelerde düştük?", "Sitemin en önemli 5 sorunu ne?", "Rakibim hangi konularda benden güçlü?" ya da "Başladığımızdan bu yana neler değişti?" diye sorabilirsiniz. Anlık görüntüleri listeleyip karşılaştırmak ücretsizdir; yeni görüntü almak ücretli verilerle aynı onaya bağlıdır.

**Ücretli veri izninizle alınır.** Asistan önce saklanan verilere bakar. Taze veri gerekiyorsa önce fiyatı (kredi ve dolar) söyler ve onayınızı bekler. Kendi başına harcama yapamaz; aylık bütçeleriniz burada da geçerlidir.

**Masaüstünde:**
1. **Ayarlar → AI asistanları** bölümündeki MCP ayarlarını kopyalayın.
2. Asistanınızın MCP ayarlarına yapıştırın. Örneğin Claude Desktop'ta `claude_desktop_config.json` dosyasına, Claude Code'da gösterilen `claude mcp add …` komutuyla eklenir.
3. Asistan bu programı `mcp` ile penceresiz başlatır; ayrıca bir şey kurmanız gerekmez. Aynı veri klasörünü kullanır ve program açıkken de çalışır.

**Web'de (app.octopuson.com), oturum açarak (önerilen):** ChatGPT, Claude, Cursor, Codex ve Claude Code yalnızca adresle bağlanır, kopyalanacak anahtar yoktur.
1. Asistana `https://app.octopuson.com/mcp` adresini verin:
   - **ChatGPT ve Claude'da:** bu adresle özel bir bağlayıcı (connector) ekleyin.
   - **Cursor ve Codex'te:** HTTP türünde bir MCP sunucusu olarak ekleyin.
   - **Claude Code'da:** `claude mcp add --transport http octopuson-platform https://app.octopuson.com/mcp` komutunu çalıştırın, ardından Claude Code'da `/mcp` yazın.
2. Asistan tarayıcıda bir sayfa açar. Oturum açık değilse önce OctopusOn SEO hesabınızla oturum açarsınız.
3. Onay sayfası şunları gösterir:
   - hangi asistanın bağlanmak istediğini (doğrulanmış adresi varsa ✓ ile);
   - seçimden sonra hangi adrese ya da bu bilgisayardaki hangi programa dönüleceğini;
   - asistanın neler yapabileceğini.

   Bağlantıyı kendiniz başlattıysanız **İzin ver**'e basın. Ücretli veri yine yalnızca sohbette fiyatı onayladığınızda alınır.
4. Bağlı asistanlar **Ayarlar → AI asistanları → Bağlı asistanlar** listesinde görünür: adı, adresi, ne zaman bağlandığı ve en son ne zaman kullandığı. **Bağlantıyı kes** bağlantıyı hemen kapatır.

Bu girişin ayrıntıları:
- **Oturum süresi.** Asistanın oturumu bir saatlik anahtarlarla sürer. Asistan bunları 30 güne kadar kendisi yeniler.
- **Sınır.** En fazla 20 bağlantı tutulur; yenisi eklenince en uzun süredir kullanılmayan çıkar.
- **Hesap erişimi.** my.octopuson.com'da programın erişimini kaldırırsanız tüm bağlantılar da durur.

**Web'de, erişim anahtarıyla (oturum açamayan asistanlar için):**
1. **Ayarlar → AI asistanları → Erişim anahtarları** bölümünde yeni anahtara bir ad verin (örn. "Claude Desktop") ve **Anahtar oluştur**'a basın.
2. Anahtar yalnızca bir kez gösterilir. Hazır MCP ayarlarını hemen kopyalayın: adres `https://app.octopuson.com/mcp`, başlık `Authorization: Bearer opt_…`.
3. Her asistana ayrı anahtar oluşturun; en fazla 10 anahtarınız olabilir. Kullanmadığınız anahtarı **İptal et** ile kapatın. my.octopuson.com'da programın erişimini kaldırırsanız tüm anahtarlar da çalışmaz.

**Hazır beceriler (skills):** `distribution/geo-seo-platform/skills/` klasöründe asistanlar için beş beceri bulunur:
- `seo-audit`: site denetimi
- `keyword-research`: anahtar kelime araştırması
- `competitor-analysis`: rakip analizi
- `geo-visibility`: AI görünürlüğü
- `seo-coach`: haftalık değerlendirme ve sonraki adımlar

Claude Code'da bu klasörleri `~/.claude/skills/` içine kopyalayın. Claude uygulamalarında bir beceri klasörünü zip yapıp **Ayarlar → Yetenekler** bölümünden yükleyin.

**Komut satırı:** `octopuson-platform` komutu programın tüm işlemlerini penceresiz çalıştırır. Komut, GitHub'daki sürüm sayfasında Windows, macOS ve Linux arşivleri olarak bulunur:
- `octopuson-platform projects`: projeleri listeler.
- `octopuson-platform call rank_report '{"project_id":1}'`: herhangi bir işlemi çalıştırır; JSON alır, JSON döndürür.
- `octopuson-platform commands`: tüm işlemleri listeler.

**0.2.0 ile gelen araçlar:**
- **Ücretsiz:**
  - proje paneli, fırsatlar, uyarılar, proje hafızası (asistan **remember** ile not da ekleyebilir);
  - anahtar kelime listeleri, içerik brief'leri;
  - link çalışmaları, Core Web Vitals, metrik geçmişi.
- **İşlemler:**
  - **Kelimeyi takibe ekleme** ücretsizdir.
  - Ücretli olanlar: şimdi sıra kontrolü, AI sorularını sorma, içerik brief'i oluşturma ve webde site denetimi. Bunlar önce fiyatı söyler ve ancak onayınızla başlar.
- **Ücretli araştırma:** **keyword_insights** bir kelimenin geçmişini, SERP gücünü, ana konusunu ve diğer ülkelerdeki aramalarını verir.

## 14. Masaüstü ve web eşitlemesi

Masaüstü programında OctopusOn SEO hesabınızı bağladığınızda projeleriniz app.octopuson.com ile kendiliğinden eşitlenir. Bir tarafta yaptığınız değişiklik birkaç saniye içinde, en geç yarım dakikada öbür tarafta görünür.

- **Eşitlenenler:**
  - projeler, rakipler ve marka adları;
  - izlenen yerler ve anahtar kelimeler, AI soruları ve ayarları;
  - anahtar kelime listeleri, rapor markası ve raporlar;
  - biten sıralama kontrolleri, AI yanıtları, site denetimleri, Search Console verileri ve anlık görüntüler;
  - ödenmiş alan adı, backlink, anahtar kelime ve LLM Mentions raporları. Bir tarafta ödediğiniz rapor öbür tarafta yeniden ödenmez.
- **Eşitlenmeyenler:** kendi API anahtarlarınız, ödeme şekli ve bütçe ayarları, harcama tablosu ve Google oturumu. Bunlar her cihazda ayrıdır.
- **Zamanlanmış işler:** eşitleme açıkken günlük/haftalık sıralama, AI görünürlüğü, denetim, Search Console ve anlık görüntü işleri web sunucusunda çalışır; bilgisayarınız kapalıyken de. Krediyle ya da webde girdiğiniz anahtarlarla ödenir. Elle başlattığınız işler başlattığınız yerde çalışır. Eşitlemeyi kapatırsanız zamanlanmış işler yine masaüstünde çalışır.
- **İlk eşitleme:** hem bilgisayarınızda hem webde proje varsa program sorar:
  - **Birleştir** (önerilen): iki taraftaki projelerin hepsi her yerde olur.
  - **Webdekini bu bilgisayardakiyle değiştir.**
  - **Bu bilgisayardakini webdekiyle değiştir.**
  - **Şimdilik eşitleme.**

  Başka bir hesap bağladığınızda ya da webdeki veriler yedekten döndüğünde de aynı soru gelir.
- **Denetim ayrıntıları:** denetimi yapan bilgisayar tarama dosyasını (en fazla 30 MB) webe gönderir. Her projenin son denetiminin ayrıntıları öbür tarafa da gelir.
- **Ayarlar → Hesapla eşitleme:** son eşitleme zamanı, gönderilmeyi bekleyen değişiklikler, **Şimdi eşitle** ve **Eşitlemeyi kapat**.

## 15. Ayarlar

- **Hesapla eşitleme (masaüstü):** eşitlemenin durumu, **Şimdi eşitle** ve açma/kapama (bkz. 14. bölüm). Web sürümünde bu kart yalnızca nasıl çalıştığını anlatır.
- **Dil:** Türkçe, English, Deutsch veya Español.
- **Vekil sunucu (proxy):** yalnızca masaüstünde; istekleri bir vekil sunucudan geçirmek için.
- **AI asistanları:** MCP ayarları ve web'de erişim anahtarları (bkz. 13. bölüm).
- **Ekip (web):** ekip adı, üyeler, davetler ve ekipten ayrılma (bkz. 15b).
- **Çıkış yap (web):** yalnızca o tarayıcının oturumunu kapatır. Planlanmış işler hesabınızla çalışmaya devam eder. Tamamen durdurmak için my.octopuson.com'da **Jetonlar** sayfasından programın erişimini kaldırın.

## 15b. Ekip (web)

Ajansınızdaki kişileri ya da müşterilerinizi web'deki çalışma alanınıza davet edebilirsiniz. Herkes kendi OctopusOn SEO hesabıyla oturum açar. Üyeler sizin projelerinizde çalışır; ücretli veri sizin krediniz ya da anahtarlarınızla, aylık bütçeleriniz içinde ödenir.

**Roller:**

| Rol | Neler yapabilir |
|---|---|
| Sahip | Her şey; yönetici atamak yalnızca sahipte. |
| Yönetici | Kaynaklar, anahtarlar, bütçeler ve üyeler dahil her şey (diğer yöneticiler hariç). |
| Editör | Projelerde çalışır, aylık bütçeler içinde ücretli veri alır. Kaynaklar sayfasını görmez. |
| İzleyici | Bütün projeleri ve raporları görür, PDF indirir; bir şey değiştirmez ve harcamaz. |
| Müşteri | Yalnızca kendisine açtığınız projelerin sonuçlarını ve raporlarını görür. |

**Müşterinin gördükleri ve görmedikleri:**
- **Gördükleri:** Proje paneli, Sıralama Takibi, Yerel SEO, Site Denetimi, AI Görünürlüğü, Search Console, Anlık Görüntüler ve Raporlar sayfaları.
- **Görmedikleri:**
  - araştırma sayfaları;
  - fırsatlar, uyarılar ve proje hafızası;
  - kaynaklar ve harcama.

**Davet etmek:**
1. **Ayarlar → Ekip** bölümünde isterseniz ekibe bir ad verin (örn. ajansınızın adı).
2. **Birini davet edin** formuna e-posta adresini ve rolü yazın; Müşteri için göreceği projeleri işaretleyin. **Davet et**'e basın.
3. Davet bağlantısını kopyalayıp gönderin. Sunucunun e-posta ayarı varsa bağlantı e-postayla da gider. Bağlantı 7 gün geçerlidir, bir kez kullanılır ve yalnızca o e-posta adresinin OctopusOn SEO hesabıyla kabul edilir.
4. Davet edilen kişi bağlantıyı açar, oturum açar ve **Daveti kabul et**'e basar. Artık sizin çalışma alanınızda çalışır.

**Üyeleri yönetmek:**
- **Bekleyen davetler.** Listede görünür; **Geri al** ile iptal edilir.
- **Rol değiştirmek.** Üyenin rolünü listeden değiştirip **Kaydet**'e basın; Müşteri'nin projelerini aynı yerden değiştirirsiniz.
- **Çıkarmak.** **Çıkar** üyeyi hemen çıkarır. O alan için oluşturduğu erişim anahtarları ve asistan bağlantıları da sona erer.
- **Sınır.** Bir çalışma alanında en çok 20 üye ve 20 bekleyen davet olabilir.

**Üye olarak çalışmak:**
- **Geçiş.** Kenar çubuğundaki **Çalışma alanı** seçicisinden kendi alanınızla üye olduğunuz alanlar arasında geçersiniz.
- **İzinler.** Rolünüzün izin vermediği düğmeler görünmez ya da "Rolünüz veri satın alamaz" yazar.
- **Ayrılmak.** **Ayarlar → Ekip → Ekipten ayrıl** ile ayrılırsınız.
- **AI asistanları.** Asistanı bağlarken (onay sayfasında ya da erişim anahtarı oluştururken) hangi çalışma alanını kullanacağını seçersiniz. Asistan o alanda sizin rolünüzle çalışır.
- **Masaüstü.** Masaüstü programı yalnızca kendi alanınızla eşitlenir.

## 16. Proje paneli, fırsatlar ve uyarılar

**Proje paneli** (kenar çubuğunda Pano'nun altında) projenin her şeyini tek sayfada gösterir:
- her modülün ana rakamları, mini grafikleri ve değişimi;
- önce yapılacak ilk on iş;
- son uyarılar;
- sıradaki zamanlanmış işler;
- bu ayın harcaması.

Pano'daki proje kartları buraya açılır.

**Fırsatlar** sekmesi, verilerinizden kurallarla çıkan işleri değerine ve emeğine göre sıralar. Örnekler:
- ilk sıralara yakın kelimeler;
- düşük tıklama oranı ve tıklama kaybeden sayfalar;
- yamyamlaşma;
- denetim sorunları, yetim ve zayıf linkli sayfalar;
- Core Web Vitals;
- AI'ın rakibi anıp sizi anmadığı sorular;
- içerik puanı düşük sayfalar;
- haritada zayıf kelimeler;
- hızla büyüyen rakipler;
- geri kazanılacak linkler.

Her fırsat tahmini ek tıklamayı (ay başına), emeği ve işin yapılacağı sayfayı gösterir. **Tamamlandı** 30 gün gizler, sorun sürüyorsa geri getirir. **Ertele** bir hafta gizler, **Yok say** kalıcı gizler. Hesaplama ücretsizdir.

**Uyarılar** sekmesinde neyin bildirileceğini seçersiniz:
- **Sıralama ve görünürlük:**
  - kelime en az N sıra düşerse ya da ilk 10'dan çıkarsa;
  - görünürlük %X düşerse.
- **Search Console:** tıklamalar önceki döneme göre %X düşerse.
- **Site denetimi:** sağlık N puan düşerse ya da yüksek öncelikli yeni sorun çıkarsa.
- **AI görünürlüğü:** anılma oranı N puan değişirse.
- **Yerel SEO:** ses payı düşerse ya da 1–2 yıldızlı yeni yorum gelirse.
- **Rakipler:** bir rakip hızla büyürse (anlık görüntülerden).
- **Haftalık link izleyici:** yeni ve kaybedilen link veren siteler. Ücretlidir (haftada yaklaşık 0,05 $) ve varsayılan olarak kapalıdır.

Uyarılar şuralarda görünür:
- uygulama içinde, zil ve uyarı geçmişi;
- webde e-posta: **Anında** ya da **Günlük özet** (sabah 06:00 UTC'den sonra), en çok 5 alıcıya;
- masaüstünde sistem bildirimi.

Eşitleme açıkken uyarıları web arar; aynı uyarı iki kez gelmez.

**Hafıza** sekmesine işletmeyi anlatan notlarınızı yazın:
- ne sattığı ve nerede;
- kime hitap ettiği;
- üslubu: nasıl konuştuğu, hangi sözlerden kaçındığı;
- izlenecek rakipler;
- alınan kararlar ve denenenler.

AI ile yazım (brief, sayfa iyileştirme, yorum cevabı) bu notlara uyar. MCP ile bağlı asistanlar da hafızayı okur ve öğrendiklerini tarihli not olarak ekler. Hafıza proje gibi eşitlenir ve en çok 20.000 karakter tutar. Buraya anahtar, parola ya da müşterilerin kişisel verilerini yazmayın.

## 17. Yerel SEO

İşletmenizin Google Haritalar'daki yerini gösterir.
1. **İşletmenizi bulun:** adını yazın, listeden seçin. Profil bilgileri ve çevredeki rakip işletmeler ücretli raporlardır; fiyat önce görünür.
2. **Kelimeleri ve ızgarayı seçin:**
   - en çok 20 kelime;
   - 3×3 ile 9×9 arası ızgara;
   - 0,2–50 km yarıçap.
3. **Ölçün:**
   - Elle kontrol canlı yapılır (nokta başına 0,002 $).
   - Haftalık ya da aylık kontrol kuyruktan geçer (nokta başına 0,0006 $); 7×7 ızgara kelime başına yaklaşık 0,03 $.

**Sonuçlar:**
- her noktada sıranız (harita üzerinde);
- ortalama sıra (ARP) ve yerel ses payı (SoLV);
- her noktada ilk üç rakip;
- zaman içindeki değişim.

**Yorumlar** sekmesi yeni yorumları ve puan eğilimini gösterir. Bir yoruma yanıt taslağı hazır şablondan gelir ya da kendi AI anahtarınızla yazılır. Krediyle yerel SEO, ağ geçidi bu uçları açana kadar kullanılamaz; sayfa bunu söyler.

## 18. İçerik

**İçerik** sayfası bir kelime için yazım brief'i hazırlar:
1. Kelimeyi yazın ve **Brief oluştur**'a basın. Kelimenin sonuç sayfası alınır; Anahtar Kelimeler'de taze saklanıyorsa ücretsizdir.
2. İlk 10 sayfa okunur. Brief şunları önerir:
   - kullanılacak terimler;
   - başlık iskeleti;
   - cevaplanacak sorular;
   - hedef uzunluk ve arama niyeti;
   - sitenizden iç link önerileri.
3. **Taslak düzenleyici:** yazdıkça içerik puanı (0–100) ve eksikler canlı güncellenir. Bir adresi de puanlayabilirsiniz.

**Sayfa denetleyici**, takip edilen ve Search Console'daki sayfalarınızı hedef kelimelerine göre puanlar.

**AI ile yazım** isteğe bağlıdır:
- brief'i ya da sayfa iyileştirmelerini Claude, ChatGPT veya Gemini anahtarınızla yazdırabilirsiniz;
- kendi OpenAI uyumlu sunucunuzla da (OpenRouter, Ollama, LM Studio) yazdırabilirsiniz; bkz. Kaynaklar;
- asistan, proje sayfasının **Hafıza** sekmesindeki notlarınıza uyar;
- fiyat önce gösterilir;
- krediyle yazım, ağ geçidine asistan bağlantısı eklenene kadar kapalıdır.

## Gizlilik

- **Kendi anahtarınızla:** istekler doğrudan sağlayıcıya gider.
- **Kredili modda:** istekler octopuson üzerinden geçer, ama içerikleri saklanmaz; yalnızca hangi kaynağın ne kadar kullanıldığı kaydedilir.
- **AI asistanları:** asistanın okuduğu veriler, asistanın kendi sağlayıcısına (örn. Anthropic, OpenAI) gider. Bunun için o sağlayıcının gizlilik koşulları geçerlidir. Sunucu erişim anahtarının kendisini değil, yalnızca özetini (hash) saklar.
- **Paylaşılan raporlar:** bağlantıyı bilen herkes raporu görür; bağlantıyı kaldırınca kapanır. Sunucu bağlantının kendisini değil, yalnızca özetini (hash) saklar.
- **Google (Search Console, Analytics):** veriler doğrudan Google'dan okunur, octopuson'dan geçmez. Google'ın verdiği yenileme anahtarı diğer anahtarlarınızla birlikte şifreli saklanır.
- **Masaüstünde:** projeleriniz ve saklanan veriler bilgisayarınızdadır. Eşitleme açıkken aynı veriler hesabınızın web alanında da tutulur; kendi API anahtarlarınız bilgisayarınızdan çıkmaz.
- **Web'de:** veriler hesabınıza özel klasördedir. Anahtarlarınız ve hesap jetonunuz şifrelenerek saklanır.
