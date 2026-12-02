"""Declarative builtin math font roles sharing the Figure font manifest."""
import matplotlib as mpl
from matplotlib import font_manager
from .font_declarations import identity
from .numeric_math import declarations


def extended_declarations(identity_cache):
    records,chains=declarations(identity_cache)
    by_path={record[1]:index+1 for index,record in enumerate(records)}
    by_path[font_manager.findfont('DejaVu Sans')]=0
    def face(spec):
        path=font_manager.findfont(spec)
        if path not in by_path:
            records.append(identity(path,identity_cache));by_path[path]=len(records)
        return by_path[path]
    specs={
        'dejavusans':dict(rm='DejaVu Sans',it='DejaVu Sans:italic',bf='DejaVu Sans:weight=bold'),
        'dejavuserif':dict(rm='DejaVu Serif',it='DejaVu Serif:italic',bf='DejaVu Serif:weight=bold'),
        'stix':dict(rm='STIXGeneral',it='STIXGeneral:italic',bf='STIXGeneral:weight=bold',
            nonunirm='STIXNonUnicode',nonuniit='STIXNonUnicode:italic',nonunibf='STIXNonUnicode:weight=bold'),
        'cm':{name:name for name in ['cmmi10','cmr10','cmti10','cmsy10','cmb10','cmex10','cmss10','cmtt10']},
        'custom':{role:mpl.rcParams['mathtext.'+role] for role in ['rm','it','bf']},
    }
    specs['stixsans']=specs['stix']
    faces={family+'.'+role:face(spec) for family,roles in specs.items() for role,spec in roles.items()}
    # Dummy-symbol fallback in CM is delegated to STIX; its ordinary aliases
    # still describe the same verified files for explicit resource lookup.
    faces.update({'cm.rm':faces['cm.cmr10'],'cm.it':faces['cm.cmti10'],'cm.bf':faces['cm.cmb10']})
    return records,chains,dict(faces=faces,default=mpl.rcParams['mathtext.default'],fallback=mpl.rcParams['mathtext.fallback'])
