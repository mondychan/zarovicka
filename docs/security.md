# Ochrana dat

Hlavní heslo se při založení zpracuje pomocí Argon2id (64 MiB, tři průchody, paralelismus 1). XChaCha20-Poly1305 chrání náhodný databázový klíč. API klíč má vlastní obálku odvozenou přes HKDF-SHA256. Na disku jsou mimo SQLCipher nutné kryptografické parametry, náhodná ID, šifrované obálky, zámek a před inicializací otisk jednorázového kódu.

Oprávnění klíčů kontroluje server. Kdo získá datový svazek včetně obálky i příslušné tajemství, může číst celou databázi mimo aplikaci. Odvolání klíče nechrání dříve zkopírované svazky. Vestavěné zálohy nezahrnují API obálky. Při ztrátě hlavního hesla zůstávají platné klíče použitelné přes API v uděleném rozsahu. Obnova webového přístupu ani změna hesla není dostupná.

Hostitel, reverzní proxy a klient musí být důvěryhodní. Zapněte šifrování swapu nebo ho vypněte. Při používání existují rozšifrované údaje v RAM a ve stažených výkazech. Proxy nesmí ukládat požadavky, záhlaví, soubory ani odpovědi. Web používá cookie Secure, HttpOnly a SameSite Strict. Zámek relace nemá účinek na jiné přihlášené zařízení ani na API. Nepoužívejte veřejný HTTP port. Pravidelně testujte obnovu a aktualizujte Docker i základní obraz.
