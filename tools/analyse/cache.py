import os
import struct
import subprocess
import sys

CACHE = os.environ["IPART_DYLD_CACHE"]
IPART = os.environ.get("IPART_BIN", "target/release/ipart")


def lire(adresse, taille):
    return subprocess.run([IPART, "native-dump", CACHE, hex(adresse), str(taille)], capture_output=True, check=True).stdout


def symbole(adresse):
    sortie = subprocess.run([IPART, "native-sym", CACHE, "addr", hex(adresse)], capture_output=True, text=True).stdout
    return sortie.strip().split("\n")[-1][:130]


def signe(valeur, bits):
    return valeur - (1 << bits) if valeur >> (bits - 1) else valeur


def page(adresse, mot):
    return (adresse & ~0xFFF) + (signe(((mot >> 5 & 0x7FFFF) << 2) | (mot >> 29 & 3), 21) << 12)


def suivre(cible, profondeur=0):
    mots = struct.unpack("<4I", lire(cible, 16))
    if mots[0] & 0x9F000000 == 0x10000000 and mots[2] & 0xFF000000 == 0x8B000000:
        ecart = signe(((mots[0] >> 5 & 0x7FFFF) << 2) | (mots[0] >> 29 & 3), 21)
        suite = cible + ecart + (((mots[1] >> 5) & 0xFFFF) << ((mots[2] >> 10) & 0x3F))
        return suivre(suite, profondeur + 1) if profondeur < 3 else suite
    if mots[0] & 0x9F000000 == 0x90000000 and mots[1] & 0xFFC00000 == 0x91000000 and mots[2] == 0xD61F0200:
        return suivre(page(cible, mots[0]) + ((mots[1] >> 10) & 0xFFF), profondeur + 1)
    return cible


def selecteur(cible):
    mots = struct.unpack("<4I", lire(cible, 16))
    if mots[0] & 0x9F00001F != 0x90000001 or mots[1] & 0xFFC003FF != 0x91000021:
        return None
    texte = lire(page(cible, mots[0]) + ((mots[1] >> 10) & 0xFFF), 96)
    return texte.split(b"\0")[0].decode("latin1")


def main():
    if len(sys.argv) != 3:
        sys.exit("usage : IPART_DYLD_CACHE=<cache> python3 tools/analyse/cache.py <adresse hexa> <taille hexa>")
    debut, taille = int(sys.argv[1], 16), int(sys.argv[2], 16) & ~3
    fin = debut + taille
    for i, (mot,) in enumerate(struct.iter_unpack("<I", lire(debut, taille))):
        ici = debut + i * 4
        if mot & 0x7C000000 == 0x14000000:
            cible = ici + signe(mot & 0x3FFFFFF, 26) * 4
            if not debut <= cible < fin:
                nom = selecteur(cible)
                print(hex(ici), "msg " + nom if nom else symbole(suivre(cible)))
        elif mot & 0xFF000010 == 0x54000000 or mot & 0x7E000000 == 0x34000000:
            print(hex(ici), "si ->", hex(ici + signe((mot >> 5) & 0x7FFFF, 19) * 4))
        elif mot & 0x7E000000 == 0x36000000:
            print(hex(ici), "si ->", hex(ici + signe((mot >> 5) & 0x3FFF, 14) * 4))
        elif mot in (0xD65F03C0, 0xD65F0FFF):
            print(hex(ici), "ret")


main()
