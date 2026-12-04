"""Retain C10 raw samples in an isolated source tree; never patch product files."""
import argparse
import difflib
from pathlib import Path

def main():
    p=argparse.ArgumentParser(__doc__); p.add_argument('--source',type=Path,required=True)
    args=p.parse_args(); patches=[]
    def change(name,old,new):
        path=args.source/name; before=path.read_text(encoding='utf-8'); assert old in before,(name,old)
        after=before.replace(old,new)
        patches.extend(difflib.unified_diff(before.splitlines(True),after.splitlines(True),fromfile='a/'+name,tofile='b/'+name)); path.write_text(after,encoding='utf-8')
    base='src-core/plotq-core/examples/'
    change(base+'c10_interaction_probe.rs','[2, 10_000, 100_000, 1_000_000]','[2, 100_000]')
    change(base+'c10_interaction_probe.rs','                samples.sort_unstable_by(f64::total_cmp);','''                for (frame, value) in samples.iter().enumerate() {
                    println!("raw,warm,{n},{batch},{cell},query,{frame},{value:.9}");
                }
                samples.sort_unstable_by(f64::total_cmp);''')
    change(base+'c10_interaction_probe/cold.rs','        values.sort_unstable_by(f64::total_cmp);','''        for (frame, value) in values.iter().enumerate() {
            println!("raw,{workload},{n},{cell},{phase},{frame},{value:.9}");
        }
        values.sort_unstable_by(f64::total_cmp);''')
    change(base+'c10_interaction_probe/cold.rs','[2, 10_000, 100_000, 1_000_000]','[2, 100_000]')
    change(base+'c10_interaction_probe/cold.rs','overlap(1_000_000);','overlap(100_000);')
    change(base+'c10_drag_probe.rs','[2, 10_000, 100_000, 1_000_000]','[2, 100_000]')
    change(base+'c10_drag_probe.rs','                submit.sort_unstable_by(f64::total_cmp);','''                for (frame, (s, c)) in submit.iter().zip(&complete).enumerate() {
                    println!("raw,{n},{batch},{orbit},{frame},{s:.9},{c:.9}");
                }
                submit.sort_unstable_by(f64::total_cmp);''')
    (args.source/'native-probes.patch').write_text(''.join(patches),encoding='utf-8')

if __name__=='__main__': main()
