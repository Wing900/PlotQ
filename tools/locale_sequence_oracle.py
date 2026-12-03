"""Capture CRT format-sequence validity through official time.strftime."""
import ctypes
import hashlib
import json
import locale
from pathlib import Path
import random
import time
from date_bytes_oracle import quoted


def main():
    root=Path(__file__).resolve().parents[1]
    previous=[locale.setlocale(category) for category in [locale.LC_TIME,locale.LC_CTYPE]]
    rows=[];rng=random.Random(0xB17E)
    samples=[b'',b'A',b'abc',bytes([0x80]),bytes([0xff]),bytes([0xc2,0xa3]),
             bytes([0xe4,0xb8,0xad]),bytes([0xf0,0x9f,0x98,0x80]),bytes([0xd6,0xd0]),
             bytes([0xa1,0x40]),bytes([0x81,0x40]),bytes([0xed,0xa0,0x80])]
    samples += [bytes(rng.choice([1,32,65,127,128,129,160,161,192,194,224,228,237,240,255])
                       for _ in range(rng.randrange(1,12))) for _ in range(300)]
    try:
        locale.setlocale(locale.LC_CTYPE,'C')
        for name,code_page in [('C',ctypes.windll.kernel32.GetACP()),('en_US.UTF-8',65001),('Chinese (Simplified)_China.936',936),('Japanese_Japan.932',932),('German_Germany.1252',1252)]:
            locale.setlocale(locale.LC_TIME,name)
            for sample in samples:
                text=''.join(chr(b if b<128 else 0xdc00+b) for b in sample)
                output=time.strftime(text,(2024,2,3,4,5,6,5,34,0))
                expected='Some('+quoted(bytes(ord(c) for c in output))+')' if output or not sample else 'None'
                rows.append(f'({code_page}, '+quoted(sample)+', '+expected+'),')
    finally:
        for category,name in zip([locale.LC_TIME,locale.LC_CTYPE],previous):locale.setlocale(category,name)
    data=('&[\n'+'\n'.join(rows)+'\n]\n').encode()
    path=root/'src-core/gx-locale-runtime/src/sequence_reference.rs';path.write_bytes(data)
    report=dict(system_ansi_code_page=ctypes.windll.kernel32.GetACP(),cases=len(rows),sha256=hashlib.sha256(data).hexdigest(),rejected_approach='LC_CTYPE mbstowcs validation disagreed for LC_TIME C and byte ff: C ctype maps Latin1, C time uses ANSI CP_ACP',method='Official time.strftime raw surrogateescape format, LC_CTYPE C, fixed date fields; nonempty literal output distinguishes CRT conversion failure; empty input accepted separately, with no byte suffix that can complete a DBCS lead byte')
    (root/'reports/native-locale-sequence-oracle.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf-8',newline='\n')
    print(json.dumps(report))


if __name__=='__main__':main()
