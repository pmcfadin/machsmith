import json, sys
BASE='/home/dev/projects/machsmith/round3/results/profile/cqlite/'
R='cqlite-core/src/storage/sstable/reader/parsing/row_decoder/'
BY='bytes, owner unknown'; HT='hash table, types unknown'; UN='unmapped'
RC='Vec<(Arc<str>, Value)> (RowCells)'
# key (substring of site, unique) -> (group, std_owner_view, rule, evidence)
M=[
 ('query/engine/deadline.rs:304', 'Box<future of QueryEngine::execute_inner>','Box<future of QueryEngine::execute_inner>','1b',
  '`.bounded("query.execute", Box::pin(self.execute_inner(cql)))`: boxes the async state machine of execute_inner. The future is a compiler-generated type, not a struct or enum defined in CQLite, so 1b. Callers.py credits to this line anything inlined into it, which can include the drop of the future and of what it holds.'),
 ('alloc::str::convert_while_ascii', 'String','String','2',
  'symbol only (std source not installed): body of str::to_ascii_lowercase/to_lowercase/to_uppercase, which return String. Which CQLite line called it is not in the JSON.'),
 ('<u8 as <[_]>::to_vec_in::ConvertVec>::to_vec', BY, BY,'2','symbol only: copy of a byte slice into a new buffer ([u8]::to_vec, str::to_owned/to_string, String::clone, Vec<u8>::clone). Owner not in the symbol.'),
 ('drop_glue::<cqlite_core::schema::Column>', 'Column','unresolved: several fields','2','symbol: drop of schema::Column (heap fields: name: String, data_type: String, default: Option<serde_json::Value>)'),
 ('schema/mod.rs:239', 'Column','String','1a','`pub name: String,` inside `#[derive(Debug, Clone, ...)] pub struct Column`: the field clone of Column::clone'),
 ('schema/mod.rs:243', 'Column','String','1a','`pub data_type: String,` inside `#[derive(Clone)] pub struct Column`: the field clone of Column::clone'),
 ('row_build.rs:246', 'HashMap<Arc<str>, Value>','HashMap<Arc<str>, Value>','1b','`let mut row_values: HashMap<Arc<str>, Value> = HashMap::with_capacity(cells.len() + pk_hint);` a local, not a field initialiser, so 1b'),
 ('hashbrown::raw::RawTableInner>::free_buckets', HT, HT,'2','hashbrown-0.17.1 raw.rs:3114 `alloc.deallocate(ptr, layout);` in free_buckets: frees a table; key/value types not in the symbol'),
 ('<cqlite_core::schema::Column as <[_]>::to_vec_in::ConvertVec>::to_vec', 'Column','Vec<Column>','2','symbol: [Column]::to_vec, i.e. a Vec<Column> clone'),
 ('row_data.rs:75', RC, RC,'1b','`let mut cells: RowCells = Vec::with_capacity(resolution.columns_for(false).len() + resolution.clustering_len());` RowCells is a type alias (types.rs:205 `pub type RowCells = Vec<(Arc<str>, Value)>;`), not a struct or enum, so 1b'),
 ('row_decoder/mod.rs:218', 'Arc<str>','Arc<str>','1b','`let name: Arc<str> = Arc::from(` (schema column name interned once per block in RowColumnResolution::build)'),
 ('udt.rs:605', 'String','String','1b','`}` closing is_complex_column; the only owning local of the function is `let dt = data_type.to_lowercase();` (udt.rs:567), dropped here. Mapped as the drop of that String; judgement call on a closing-brace line.'),
 ('<alloc::vec::Vec<u8>>::append_elements', 'Vec<u8>','Vec<u8>','2','symbol: Vec<u8>::append_elements (extend_from_slice growth)'),
 ('copy_nonoverlapping::<u8>', BY, BY,'2','symbol only: a byte copy; owner not in the symbol'),
 ('types.rs:1707', 'RowKey','Arc<[u8]>','1a','`Self(std::sync::Arc::from(bytes))` in RowKey::new (struct RowKey(pub Arc<[u8]>))'),
 ('select_optimizer.rs:93', 'SSTablePredicate','String','1a','`pub column: String,` inside `#[derive(Debug, Clone)] pub struct SSTablePredicate`: field clone'),
 ('types.rs:1330', 'Value','bytes::Bytes','1a','`}` closing the `Ok(mutable) => { ... }` arm of `fn compact(b: Bytes) -> Bytes` inside Value::into_owned; the arm yields `Bytes::copy_from_slice(&mutable)` or `Bytes::from(mutable)`, used as `Value::Text(compact(b))` etc. (types.rs:1337-1339). Judgement call on a closing-brace line.'),
 ('row_build.rs:161', 'Arc<str>','Arc<str>','1b','`.map(|(name, value)| (Arc::<str>::from(name), value))` in PartitionKeyCache::columns_for; element of a tuple, no CQLite struct at the line'),
 ('drop_glue::<cqlite_core::query::select_optimizer::SSTablePredicate>', 'SSTablePredicate','unresolved: several fields','2','symbol: drop of SSTablePredicate (column: String, values: Vec<Value>, ...)'),
 ('types.rs:1786', 'TableId','Arc<str>','1a','`Self(std::sync::Arc::from(name.into()))` in TableId::new (struct TableId(pub Arc<str>))'),
 ('row_decoder/mod.rs:214', UN, UN,'3','`let schema = resolve_lookup.get(col_info.name.as_str()).copied();` a borrowed-key map lookup: no allocation, drop or growth visible on the line'),
 ('parser/vint.rs:57', UN, UN,'3','`be[8 - extra..].copy_from_slice(&rest[..extra]);` a copy into a stack array: no allocation visible on the line'),
 ('drop_glue::<(alloc::string::String, alloc::string::String)>', '(String, String)','String','2','symbol: drop of a (String, String) tuple'),
 ('drop_glue::<cqlite_core::schema::TableSchema>', 'TableSchema','unresolved: several fields','2','symbol: drop of schema::TableSchema (keyspace: String, table: String, partition_keys: Vec<KeyColumn>, clustering_keys: Vec<ClusteringColumn>, ...)'),
 ('row_build.rs:26)', 'String','String','1b','`Some(table_str[..dot].to_string()),` in parse_table_id, returning (Option<String>, String)'),
 # per-case-only sites
 ('Box<bytes::bytes::Shared> as core::ops::drop::Drop>::drop', 'Box<bytes::Shared>','Box<bytes::Shared>','2','symbol: drop of the shared backing block of a bytes::Bytes'),
 ('complex_column.rs:1531', 'String','String','1b','`}` closing extract_collection_element_type; all owning locals are String (type_lower = to_lowercase(), two format!() prefixes). Closing-brace judgement.'),
 ('complex_column.rs:1582', 'String','String','1b','`let value_type = inner[split_pos + 1..].trim().to_string();`'),
 ('complex_column.rs:1209', 'Vec<u8>','Vec<u8>','1b','`let path_bytes = data[offset..offset + path_len_usize].to_vec();`'),
 ('row_framing.rs:735', 'Vec<u8>','Vec<u8>','1b','`let key_bytes = data[layout.key_range].to_vec();` a local; it is passed to RowKey::new on line 737, but the line itself builds a Vec<u8>'),
 ('row_data.rs:828', RC, RC,'1b','`cells.push((Arc::clone(&ctp.name), value));` growth of cells: RowCells'),
 ('raw_value/reporting.rs:544', UN, UN,'3','`}` closing parse_value_from_raw_bytes_reporting (reporting.rs:73-544); too many locals to name one dropped value'),
 ('timestamp_policy.rs:267', 'Vec<(TableId, RowKey, ScanRow, i64)>','Vec<(TableId, RowKey, ScanRow, i64)>','1b','`pending.push((` with `pending: &mut Vec<Self::Row>`, `type Row = (TableId, RowKey, ScanRow, i64);` (growth of the pending vector; the tuple fields are clones on later lines)'),
 ('partition_extent.rs:172', 'ScanRow','Vec<ScanRow>','1b','`rows.push(entry_value);` with `let mut rows: Vec<ScanRow> = Vec::new();` (line 136); Vec<T> of a CQLite type groups with T'),
 ('<cqlite_core::types::Value as <[_]>::to_vec_in::ConvertVec>::to_vec', 'Value','Vec<Value>','2','symbol: [Value]::to_vec, a Vec<Value> clone'),
 ('drop_glue::<[alloc::string::String]>', '[String]','String','2','symbol: drop of a slice of String'),
 ('drop_glue::<cqlite_core::query::result::QueryResult>', 'QueryResult','unresolved: several fields','2','symbol: drop of QueryResult'),
 ('drop_glue::<cqlite_core::types::ScanRow>', 'ScanRow','unresolved: several fields','2','symbol: drop of ScanRow'),
 ('limit_pushdown/mod.rs:559', 'QueryRow','Vec<QueryRow>','1b','`let mut out = Vec::with_capacity(cap.map_or(total, |c| c.min(total)));` in a function returning Result<Vec<QueryRow>>; Vec<T> of a CQLite type groups with T'),
 ('row_build.rs:261', RC, RC,'1b','`}` closing `for (name, col_value) in cells {`: end of the loop that consumes cells (RowCells); the drop of the consumed vector. Closing-brace judgement.'),
 ('encoding.rs:289', 'Vec<u8>','Vec<u8>','1b','`out.push(OSS50_NEXT_COMPONENT);` with `let mut out = Vec::new();` returned as BtiResult<Vec<u8>>'),
 ('read_shape.rs:67', UN, UN,'3','`elements.into_iter().map(|(_, v)| v).collect()`: builds a Vec<Value> and drops a Vec<(Vec<u8>, Value)> with its Vec<u8> paths on one line; two groups, no enclosing CQLite type'),
]
NOT_TYPE={BY,HT,UN}
def lookup(site):
    hit=[m for m in M if m[0] in site]
    assert len(hit)==1,(site,[h[0] for h in hit])
    return hit[0]
P={t:json.load(open(BASE+f'{t}-br/read.json')) for t in 'ABC'}
out={'task':'round 3 task 12, H3 regroup','method':'H3-regroup-method.md','bucket':'allocator','workload':'read',
     'inputs':{t:{'file':f'{t}-br/read.json','ledger':{'A':'R3-000012','B':'R3-000013','C':'R3-000014'}[t],'commit':P[t]['commit'],'samples':P[t]['samples'],'bucket_samples':P[t]['bucket_samples']['allocator']} for t in 'ABC'},
     'threshold_pct':25.0,'site_cutoff_pct':0.5}
# site counts
cnt={}
meta={}
for t in 'ABC':
    d=P[t];S=d['samples'];B=d['bucket_samples']['allocator']
    ns=[(s, s['share_of_workload']*S/100) for s in d['sites']['allocator']]
    for s,n in ns: assert abs(n-round(n))<1e-6,(s,n)
    wr=[round(n)*100/s['share_of_bucket'] for s,n in ns]
    WR=round(sum(wr)/len(wr)); assert max(abs(w-WR) for w in wr)<0.51,(min(wr),max(wr))
    listed=sum(round(n) for _,n in ns)
    r=lambda pct: round(pct*WR/100)
    m={'B':B,'WR':WR,'listed':listed,'other':r(d['other_sites_pct']['allocator']),'incons':r(d['inconsistent_pct']['allocator']),'nocaller':r(d['no_caller_pct']['allocator']),'norec':B-WR}
    assert m['listed']+m['other']+m['incons']+m['nocaller']==WR,(m)
    meta[t]=m
    for s,n in ns: cnt.setdefault(s['site'],{})[t]=round(n)
out['counts']=meta
sites=[]
small={t:0 for t in 'ABC'}
grp={};view={}
for site,c in cnt.items():
    sh={t:100*c.get(t,0)/meta[t]['B'] for t in 'ABC'}
    if max(sh.values())<0.5:
        for t in 'ABC': small[t]+=c.get(t,0)
        sites.append({'site':site,'group':'small sites','samples':c}); continue
    k,g,v,rule,ev=lookup(site)
    sites.append({'site':site,'group':g,'std_owner_view':v,'rule':rule,'evidence':ev,'samples':{t:c.get(t) for t in 'ABC'},'share_of_bucket':{t:round(sh[t],3) for t in 'ABC'},'missing_from_top25':[t for t in 'ABC' if t not in c]})
    for t in 'ABC':
        grp.setdefault(g,{t:0 for t in 'ABC'})[t]+=c.get(t,0)
        view.setdefault(v,{t:0 for t in 'ABC'})[t]+=c.get(t,0)
sites.sort(key=lambda s:-max((s.get('share_of_bucket') or {'x':0}).values()))
out['sites']=sites
def rows(g):
    res=[]
    for name,c in g.items():
        sh={t:round(100*c[t]/meta[t]['B'],2) for t in 'ABC'}
        res.append({'group':name,'is_type':name not in NOT_TYPE and not name.startswith('unresolved'),'samples':c,**sh,'lowest':min(sh.values())})
    res.sort(key=lambda r:(not r['is_type'],-r['lowest']))
    return res
G=rows(grp); out['groups']=G
other=[]
for name,key in [('small sites',None),('outside top 25','other'),('inconsistent stacks','incons'),('no caller','nocaller'),('no branch records','norec')]:
    c={t:(small[t] if key is None else meta[t][key]) for t in 'ABC'}
    sh={t:round(100*c[t]/meta[t]['B'],2) for t in 'ABC'}
    other.append({'group':name,'is_type':False,'samples':c,**sh,'lowest':min(sh.values())})
out['other_rows']=other
for t in 'ABC':
    tot=sum(r['samples'][t] for r in G+other); assert tot==meta[t]['B'],(t,tot,meta[t]['B'])
typed={t:sum(r['samples'][t] for r in G if r['is_type']) for t in 'ABC'}
out['typed_share']={t:round(100*typed[t]/meta[t]['B'],2) for t in 'ABC'}
out['not_typed_share']={t:round(100-100*typed[t]/meta[t]['B'],2) for t in 'ABC'}
top=[r for r in G if r['is_type']][0]
cands=[r['group'] for r in G if r['is_type'] and r['lowest']>=25.0]
out['verdict']=('candidate for slot 4: '+', '.join(cands)) if cands else 'H3 closed: no rule'
cu={t:sum(r['samples'][t] for r in G if not r['is_type'])+small[t]+meta[t]['other'] for t in 'ABC'}
b1={t:round(100*(top['samples'][t]+cu[t])/meta[t]['B'],2) for t in 'ABC'}
b2={t:round(100*(top['samples'][t]+cu[t]+meta[t]['incons']+meta[t]['nocaller']+meta[t]['norec'])/meta[t]['B'],2) for t in 'ABC'}
out['bounds']={'group':top['group'],'bound1':b1,'bound2':b2}
out['typed_only']=[{'group':r['group'],**{t:round(100*r['samples'][t]/typed[t],2) for t in 'ABC'}} for r in G if r['is_type']]
for r in out['typed_only']: r['lowest']=min(r[t] for t in 'ABC')
out['std_owner_view']=rows(view)
# per case
pc={}
for case in P['A']['per_case_sites']:
    g={}
    lst={}
    for t in 'ABC':
        tot=0
        for s in P[t]['per_case_sites'][case]['allocator']:
            grp_=lookup(s['site'])[1]
            g.setdefault(grp_,{x:0.0 for x in 'ABC'})[t]+=s['share_of_bucket']; tot+=s['share_of_bucket']
        lst[t]=round(tot,2)
    rr=[{'group':k,'is_type':k not in NOT_TYPE,**{t:round(v[t],2) for t in 'ABC'},'lowest':round(min(v.values()),2)} for k,v in g.items()]
    rr.sort(key=lambda r:(not r['is_type'],-r['lowest']))
    pc[case]={'top10_total':lst,'groups':rr}
out['per_case']=pc
out['per_case_note']='denominator: the case\'s allocator samples with branch records; only the top 10 sites per case are in the input'
persite=sorted({s['site'] for t in 'ABC' for c in P[t]['per_case_sites'].values() for s in c['allocator']}-set(cnt))
out['per_case_only_sites']=[dict(zip(('site','group','std_owner_view','rule','evidence'),(s,)+lookup(s)[1:])) for s in persite]
json.dump(out,open(sys.argv[1],'w'),indent=1)
# print md pieces
def tab(rs):
    print('| group | A | B | C | lowest |\n|---|---:|---:|---:|---:|')
    for r in rs: print(f"| {r['group'].replace('|','/')} | {r['A']:.2f} | {r['B']:.2f} | {r['C']:.2f} | {r['lowest']:.2f} |")
print(out['verdict']); print(meta)
tab(G+other); print('typed',out['typed_share'],'not',out['not_typed_share'],'bounds',out['bounds'])
print('\nTYPED ONLY'); tab(out['typed_only'])
print('\nVIEW'); tab(out['std_owner_view'])
for c,v in pc.items():
    print('\n###',c,'top10 total',v['top10_total']); tab(v['groups'])
