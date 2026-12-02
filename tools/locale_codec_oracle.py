"""Freeze CPython locale transport through its C API in an isolated oracle only."""
import ctypes
import hashlib
import json
import locale
from pathlib import Path
import platform
import random
from date_bytes_oracle import quoted


def points(text):
    return '&[' + ','.join(str(ord(c)) for c in text) + ']'


def main():
    root = Path(__file__).resolve().parents[1]
    encode = ctypes.pythonapi.PyUnicode_EncodeLocale
    encode.argtypes = [ctypes.py_object, ctypes.c_char_p]
    encode.restype = ctypes.py_object
    decode = ctypes.pythonapi.PyUnicode_DecodeLocaleAndSize
    decode.argtypes = [ctypes.c_char_p, ctypes.c_ssize_t, ctypes.c_char_p]
    decode.restype = ctypes.py_object
    previous = locale.setlocale(locale.LC_CTYPE)
    rng = random.Random(0xC0DEC)
    strings = ['', 'ABC %Y', 'é € 中', '😀', 'A😀B', '😀\ud800', '\ud800', '\udcff',
               '\udc80\udce6', 'a\ud800z', 'a\udcffz', '星期四', '日本語', 'العربية']
    strings += [chr(c) for c in range(1, 512)]
    alphabet = 'abcdefé€中😀\ud800\udcff\udc80\u2000'
    strings += [''.join(rng.choice(alphabet) for _ in range(rng.randrange(1, 10))) for _ in range(200)]
    data = [b'', b'ASCII %Y', '星期四二月'.encode(), 'é € 😀'.encode()]
    data += [bytes([b]) for b in range(1, 256)]
    data += [bytes([a, b]) for a in range(128, 256) for b in [1, 32, 64, 127, 128, 159, 191, 192, 254, 255]]
    data += [bytes(rng.randrange(1, 256) for _ in range(rng.randrange(1, 16))) for _ in range(200)]
    encoded, decoded, names = [], [], []
    try:
        for requested in ['C', previous, 'en_US.UTF-8', 'de_DE.UTF-8', 'fr_FR.UTF-8']:
            name = locale.setlocale(locale.LC_CTYPE, requested)
            if name in names:
                continue
            names.append(name)
            for text in strings:
                try:
                    output = encode(text, b'surrogateescape')
                    expected = 'Ok(' + quoted(output) + ')'
                except UnicodeEncodeError as error:
                    expected = f'Err({error.start})'
                encoded.append(f'({json.dumps(name)}, {points(text)}, {expected}),')
            for raw in data:
                output = decode(raw, len(raw), b'surrogateescape')
                decoded.append(f'({json.dumps(name)}, {quoted(raw)}, {points(output)}),')
    finally:
        locale.setlocale(locale.LC_CTYPE, previous)
    nul = []
    for text in ['\0', 'A\0B', 'A\0😀', 'A\0\ud800']:
        try:
            encode(text, b'surrogateescape')
            raise AssertionError('source accepted NUL')
        except ValueError as error:
            nul.append(dict(operation='encode', input=[ord(c) for c in text], error=type(error).__name__, message=str(error)))
    for raw in [b'\0', b'A\0B', b'\xff\0']:
        try:
            decode(raw, len(raw), b'surrogateescape')
            raise AssertionError('source accepted NUL')
        except ValueError as error:
            nul.append(dict(operation='decode', input=list(raw), error=type(error).__name__, message=str(error)))
    fixtures = {}
    folder = root/'src-core/gx-locale-runtime/src'
    for name, rows in [('encode_reference.rs', encoded), ('decode_reference.rs', decoded)]:
        raw = ('&[\n'+'\n'.join(rows)+'\n]\n').encode()
        (folder/name).write_bytes(raw)
        fixtures[name] = hashlib.sha256(raw).hexdigest()
    report = dict(python=platform.python_version(), platform=platform.platform(), locales=names,
                  encode=len(encoded), decode=len(decoded), fixtures=fixtures,
                  nul=nul, scope='Independent CPython locale C-API transport; no GX runtime imported')
    (root/'reports/native-locale-codec-oracle.json').write_text(json.dumps(report, indent=2)+'\n', encoding='utf-8', newline='\n')
    print(json.dumps(report, indent=2))


if __name__ == '__main__':
    main()
