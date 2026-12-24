#!/usr/bin/env python3
"""Audit MountWeazle traceability. --apply creates missing operational objects."""
import argparse
import collections
import csv
import hashlib
import json
from pathlib import Path
import re
import subprocess
import time

OWNER = 'Jaegermeiste'
REPO = 'mountweazle-firmware'
BASE = f'repos/{OWNER}/{REPO}'
URL = f'https://github.com/{OWNER}/{REPO}'
TITLE = 'MountWeazle — Development Roadmap'
MARKER = re.compile(r'<!-- mountweazle-track: ([\w-]+) -->')
EVIDENCE = 'engineering/M0_STOCK_BUILD.md'
LABELS = {
    'type': 'feature bug architecture verification documentation research maintenance technical-debt',
    'area': 'build firmware usb diagnostics telemetry configuration host drives media integrity blocks legacy release',
    'scope': 'v1 future',
}

def api(path, method='GET', data=None, pages=False):
    args = ['gh', 'api', path]
    if pages:
        args += ['--paginate']
    if method != 'GET' or data is not None:
        args += ['--method', method, '--input', '-']
    result = subprocess.run(args, input=json.dumps(data) if data is not None else None,
                            text=True, stdout=subprocess.PIPE, check=True)
    if not pages:
        return json.loads(result.stdout) if result.stdout.strip() else None
    decoder = json.JSONDecoder()
    stream = result.stdout.strip()
    items = []
    while stream:
        page, end = decoder.raw_decode(stream)
        if not isinstance(page, list):
            raise ValueError(f'Expected paginated array from {path}')
        items.extend(page)
        stream = stream[end:].lstrip()
    return items

def graph(query, **variables):
    response = api('graphql', 'POST', dict(query=query, variables=variables))
    if response.get('errors'):
        raise RuntimeError(response['errors'])
    return response['data']

def baseline(doc):
    text = (doc/'REQUIREMENTS.md').read_text()
    if not text.startswith('# Requirements Baseline 1.0\n'):
        raise ValueError('Ratified requirements version changed. Review the mapping first.')
    rows = list(csv.DictReader((doc/'TRACEABILITY.csv').open(newline='')))
    pattern = (r'^### (MW-[\w-]+) — ([^\n]+)\n\n'
               r'\*\*(V1|Future) · (M\d|F1)\*\* — ([^\n]+)\n\n'
               r'\*\*Acceptance \((T-[\w-]+)\):\*\* ([^\n]+)')
    requirements = {}
    for identifier, topic, target, milestone, rule, test, acceptance in re.findall(pattern, text, re.M):
        if identifier in requirements:
            raise ValueError(f'Duplicate requirement {identifier}')
        suffix = re.sub(r'[^\w -]', '', topic.lower()).replace(' ', '-')
        requirements[identifier] = dict(topic=topic, target=target, milestone=milestone,
            rule=rule, test=test, acceptance=acceptance,
            anchor=f'{identifier.lower()}--{suffix}')
    if len(rows) != len(requirements) or len(rows) != len({x['id'] for x in rows}):
        raise ValueError('Traceability row count or duplicate ID conflict')
    for row in rows:
        req = requirements[row['id']]
        if (row['priority'], row['milestone'], row['test_id']) != (
                req['target'], req['milestone'], req['test']):
            raise ValueError(f'Requirements and traceability conflict: {row["id"]}')
    decisions = dict(re.findall(r'^\| (ADR-\d+) \| ([^|]+) \|', (doc/'DECISIONS.md').read_text(), re.M))
    roadmap = {key: (title, detail) for key, title, detail in re.findall(
        r'^\| ((?:M\d|F1)) — ([^|]+?) \| ([^|]+?) \|',
        (doc/'ROADMAP.md').read_text(), re.M)}
    return requirements, decisions, roadmap

def plan(doc, packages):
    requirements, decisions, roadmap = baseline(doc)
    objects = {}
    for mid, (title, detail) in roadmap.items():
        refs = [key for key, req in requirements.items() if req['milestone'] == mid]
        objects[mid] = dict(title=f'{mid} — {title}', milestone=mid, kind='parent',
                            refs=refs, adrs=[], labels=['type:architecture'], blocks=[])
        objects[f'verify-{mid}'] = dict(title=f'{mid}: verify the documented exit gate',
            milestone=mid, kind='verification', refs=refs, adrs=[], labels=['type:verification'], blocks=[])
    # Rehearsals reference requirements without transferring final acceptance.
    reviews = {
        'M6': ['MW-ENG-06', 'MW-ENG-04', 'MW-DIST-02', 'MW-DIST-03'],
        'M7': ['MW-TST-02', 'MW-DIST-02', 'MW-DIST-03', 'MW-REL-02'],
        'M8': ['MW-SYS-01', 'MW-USB-05'],
    }
    for mid, refs in reviews.items():
        objects[mid]['refs'].extend(refs)
        objects['verify-' + mid]['refs'] = objects[mid]['refs'].copy()
    for line in packages.read_text().splitlines():
        mid, slug, title, refs, adrs, labels, blocks = line.split('|')
        if slug in objects:
            raise ValueError(f'Duplicate work identifier {slug}')
        refs = ['MW-'+x for x in refs.split()]
        adrs = ['ADR-'+x for x in adrs.split()]
        if (len(refs) != len(set(refs)) or len(adrs) != len(set(adrs))
                or not set(refs) <= requirements.keys() or not set(adrs) <= decisions.keys()):
            raise ValueError(f'Invalid or duplicate references in {slug}')
        for ref in refs:
            actual = requirements[ref]['milestone']
            if actual != mid and (slug, ref) not in {
                    ('production-pid', 'MW-USB-05'), ('windows', 'MW-SYS-01'),
                    ('profile-tools', 'MW-ENG-06'), ('profile-tools', 'MW-ENG-04'),
                    ('profiling', 'MW-ENG-06'), ('profiling', 'MW-ENG-04'),
                    ('alpha-guide', 'MW-DIST-03'), ('beta-guide', 'MW-DIST-03'),
                    ('future-platform', 'MW-SYS-03')}:
                raise ValueError(f'Inconsistent milestone for {slug} / {ref}')
        objects[slug] = dict(title=f'{mid}: {title}', milestone=mid, kind='work',
                            refs=refs, adrs=adrs, labels=labels.split(','), blocks=blocks.split())
    for key, item in objects.items():
        mid = item['milestone']
        item['target'] = 'Future' if mid == 'F1' else 'V1'
        item['labels'].append('scope:'+item['target'].lower())
        if item['kind'] == 'verification':
            item['blocks'] = [k for k, v in objects.items() if v['milestone'] == mid and v['kind']=='work']
        # Registry qualification can start on assignment, independently of M5.
        if item['kind'] == 'work' and mid not in ('M0', 'F1') and key != 'production-pid':
            item['blocks'].append('verify-M'+str(int(mid[1])-1))
        if item['kind'] == 'verification' and mid in reviews:
            item['blocks'].append(f'verify-M{int(mid[1:])-1}')
    active, visited = set(), set()
    def visit(key):
        if key in active:
            raise ValueError(f'Dependency cycle at {key}')
        if key in visited:
            return
        active.add(key)
        for blocker in objects[key]['blocks']:
            visit(blocker)
        active.remove(key)
        visited.add(key)
    for key in objects:
        visit(key)
    for ref, req in requirements.items():
        if not any(ref in i['refs'] and i['kind']=='work' and i['milestone']==req['milestone'] for i in objects.values()):
            raise ValueError(f'Missing primary implementation/engineering coverage for {ref}')
        if ref not in objects['verify-'+req['milestone']]['refs']:
            raise ValueError(f'Missing verification coverage for {ref}')
    missing = set(decisions)-{a for item in objects.values() for a in item['adrs']}
    if missing:
        raise ValueError(f'Unmapped ADRs: {sorted(missing)}')
    return requirements, roadmap, objects

def doc_link(filename):
    return f'{URL}/blob/{REVISION}/docs/mountweazle/{filename}'

def issue_body(key, item, requirements, roadmap, ids=None):
    mid = item['milestone']
    extra = {
        'stock': f'**Recorded partial evidence:** [stock production/debug build record]({doc_link(EVIDENCE)}), baseline `e6396e9` and upstream sync PR #1. Native build, timing regression and approved recovery remain open.',
        'native': 'M3 assesses native reads and media changes. Full write/format acceptance for MW-SYS-01 continues in M4 and M8.',
        'verify-M0': f'**Partial evidence:** [stock build and verified artifacts]({doc_link(EVIDENCE)}). Mixed-link, recovery constraints, resource budgets and the CI skeleton remain open.',
        'verify-M1': 'Complete diagnostic LUN, logs, atomic configuration and fallback before the synthetic identity acceptance experiment.',
        'production-pid': 'Private M1 evidence covers the test identity only. Verify the approved allocation, collision review, serial stability and LUN reattachment before release.',
        'future-platform': 'Track deferred roadmap capabilities. MW-SYS-03 is a cross-reference to an existing V1 portability constraint. Future formal OS qualification remains deferred.',
    }.get(key, '')
    title, scope = roadmap[mid]
    lines = [f'<!-- mountweazle-track: {key} -->', '## Objective and scope', item['title']+'.',
             f'Target: **{item["target"]}**. Primary work milestone: **{mid}**.',
             f'[Roadmap and milestone gate]({doc_link("ROADMAP.md")}) · [Architecture]({doc_link("ARCHITECTURE.md")})',
             '', scope, '', extra, '', '## Requirements and verification']
    for ref in item['refs']:
        req = requirements[ref]
        lines += [f'- [{ref}]({doc_link("REQUIREMENTS.md")}#{req["anchor"]}) ({req["target"]}, {req["milestone"]}): {req["rule"]}',
                  f'  - **{req["test"]}:** {req["acceptance"]}']
    lines += ['', '## Dependencies and architectural decisions']
    lines += [f'- Prerequisite: #{ids[b]["number"]}' if ids and b in ids else f'- Prerequisite work ID: `{b}`'
              for b in item['blocks']]
    lines += [f'- [{a}]({doc_link("DECISIONS.md")})' for a in item['adrs']]
    lines += ['', '## Evidence and acceptance',
              f'Follow the [test plan]({doc_link("TEST_PLAN.md")}) and [evidence ledger]({doc_link("STATUS.md")}). Record exact revision, method, applicable test IDs, results and evidence links. Implementation and acceptance are tracked separately.',
              'Hardware and physical-media work requires separate authorization under AGENTS.md. Quantitative risk, safety and effort remain unassessed unless supported by engineering review.']
    return '\n'.join(lines)

REVISION = 'e181a2d6c6c21d7d177d61b0ae44ddc58c8e8b79'

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--repo', type=Path, required=True)
    parser.add_argument('--packages', type=Path, default=Path(__file__).with_name('packages.txt'))
    parser.add_argument('--mapping', type=Path, default=Path(__file__).with_name('github-traceability.json'))
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument('--apply', action='store_true')
    mode.add_argument('--online-audit', action='store_true')
    mode.add_argument('--dry-run', action='store_true', help='Default offline check, no GitHub writes')
    parser.add_argument('--repo-only', action='store_true', help='Apply only repository issues, milestones and labels')
    parser.add_argument('--enable-issues', action='store_true', help='Also enable disabled repository Issues; requires Administration write')
    if (args := parser.parse_args()).enable_issues and not args.apply:
        parser.error('--enable-issues requires --apply')
    if args.repo_only and not args.apply:
        parser.error('--repo-only requires --apply')
    doc = args.repo/'docs/mountweazle'
    if args.apply and args.mapping.exists():
        saved = json.loads(args.mapping.read_text())
        for name, digest in saved.get('baseline_sha256', {}).items():
            if hashlib.sha256((doc/name).read_bytes()).hexdigest() != digest:
                raise ValueError(f'Baseline file changed: {name}. Review reconciliation before applying.')
    requirements, roadmap, objects = plan(doc, args.packages)
    counts = collections.Counter(r['target'] for r in requirements.values())
    print(f'Validated {dict(counts)}, {len(roadmap)} milestones, {len(objects)} tracked issues, all ADRs mapped.',
          flush=True)
    for mid in roadmap:
        active = [key for key, item in objects.items() if item['milestone']==mid]
        print(mid, ', '.join(active), flush=True)
    if args.apply or args.online_audit:
        operate(doc, requirements, roadmap, objects, args.mapping, args.apply, args.repo_only, args.enable_issues)

PROJECT_QUERY = '''query { viewer { id login projectsV2(first:100) { totalCount nodes { id number title url public closed } } }
repository(owner:"Jaegermeiste",name:"mountweazle-firmware") { id viewerPermission } }'''
SELECT = {
    'Priority': ['High','Normal','Low'],
    'Status': ['Backlog','Ready','In Progress','In Review','Verification','Done'],
    'Target release': ['V1','Future'],
    'Verification status': ['Not Started','Planned','In Progress','Passed','Failed','Blocked','Not Applicable'],
    'Risk classification': ['High','Medium','Low'],
    'Safety classification': ['Critical','Related','None'],
    'Hardware validation': ['Required','Not required'],
}
TEXT_FIELDS = ('Requirement references','ADR references','Verification method')
VIEWS = {
    'Development Roadmap': ('TABLE_LAYOUT', 'label:"scope:v1"'),
    'Engineering Board': ('BOARD_LAYOUT', 'label:"scope:v1" -label:"type:verification"'),
    'Requirements Coverage': ('TABLE_LAYOUT', 'is:issue'),
    'Safety and Risk': ('TABLE_LAYOUT', 'label:data-integrity,"safety:critical","safety:related","risk:high","risk:medium","risk:low",security'),
    'Verification and Validation': ('TABLE_LAYOUT', 'label:"type:verification",hardware-validation'),
    'Release Readiness': ('TABLE_LAYOUT', 'label:"scope:v1" -verification-status:Passed'),
    'Future Capabilities': ('TABLE_LAYOUT', 'label:"scope:future"'),
    'Bugs and Technical Debt': ('BOARD_LAYOUT', 'label:bug,"type:bug","type:technical-debt"'),
}
EXTRA_LABELS = ('scope:upstream','scope:mountweazle','safety:critical','safety:related',
                'risk:high','risk:medium','risk:low','hardware-validation','data-integrity','security')

def mutation(name, kind, data, fields):
    return graph(f'mutation($input:{kind}!) {{ {name}(input:$input) {{ {fields} }} }}',
                 input=data)[name]

def batch(name, kind, entries, fields, size=20):
    for start in range(0, len(entries), size):
        part = entries[start:start+size]
        variables = {f'i{n}': item for n, item in enumerate(part)}
        signature = ','.join(f'${key}:{kind}!' for key in variables)
        body = ' '.join(f'{key}:{name}(input:${key}) {{ {fields} }}' for key in variables)
        graph(f'mutation({signature}) {{ {body} }}', **variables)
        print(f'{name}: {start+len(part)}/{len(entries)}', flush=True)

def project_data(pid):
    query = '''query($id:ID!, $after:String) { node(id:$id) { ... on ProjectV2 {
      id public url fields(first:100) { nodes { ... on ProjectV2FieldCommon { id name }
              ... on ProjectV2SingleSelectField { options { id name color description } } } }
      views(first:100) { nodes { id name layout filter } }
      items(first:60, after:$after) { totalCount pageInfo { hasNextPage endCursor } nodes { id content { ... on Issue { id } ... on PullRequest { id } }
        fieldValues(first:30) { nodes {
          ... on ProjectV2ItemFieldSingleSelectValue { field { ... on ProjectV2FieldCommon { id } } }
          ... on ProjectV2ItemFieldTextValue { field { ... on ProjectV2FieldCommon { id } } }
        } }
      } }
      repositories(first:100) { nodes { id nameWithOwner } }
    } } }'''
    project = graph(query, id=pid)['node']
    items = project['items']
    while items['pageInfo']['hasNextPage']:
        cursor = items['pageInfo']['endCursor']
        page = graph(query, id=pid, after=cursor)['node']['items']
        if not page['nodes'] or page['pageInfo']['endCursor'] == cursor:
            raise ValueError('Project pagination did not advance')
        items['nodes'].extend(page['nodes'])
        items['pageInfo'] = page['pageInfo']
    if len({item['id'] for item in items['nodes']}) != items['totalCount']:
        raise ValueError('Project changed during inventory. Repeat the audit.')
    return project

def indexed(items, name):
    result = {}
    for i in items:
        key = i[name]
        if key in result:
            raise ValueError(f'Ambiguous remote object: {key}')
        result[key] = i
    return result

def persisted(path, data):
    tmp = path.with_suffix('.tmp')
    tmp.write_text(json.dumps(data, indent=2, ensure_ascii=False)+'\n')
    tmp.replace(path)

def get_links(ids):
    links = {}
    for start in range(0, len(ids), 20):
        nodes = graph('''query($ids:[ID!]!) { nodes(ids:$ids) { ... on Issue {
          id parent { id } blockedBy(first:50) { totalCount nodes { id } }
        } } }''', ids=ids[start:start+20])['nodes']
        links.update((i['id'], i) for i in nodes)
    return links

def operate(doc, requirements, roadmap, objects, mapping_path, apply, repo_only, enable_issues):
    repo = api(BASE)
    context = graph(PROJECT_QUERY)
    if (repo['full_name'] != f'{OWNER}/{REPO}' or not repo['fork']
            or repo['parent']['full_name'] != 'keirf/greaseweazle-firmware'
            or context['viewer']['login'] != OWNER or context['repository']['viewerPermission'] != 'ADMIN'):
        raise ValueError('Unexpected repository identity, ownership or permission')
    project_list = context['viewer']['projectsV2']
    if project_list['totalCount'] != len(project_list['nodes']):
        raise ValueError('Project inventory incomplete')
    matching = [i for i in project_list['nodes'] if i['title']==TITLE]
    if len(matching)>1 or (matching and matching[0]['closed']):
        raise ValueError('Ambiguous or closed roadmap project')
    if apply and not repo['has_issues']:
        if enable_issues:
            repo = api(BASE,'PATCH',{'has_issues':True})
        elif not repo_only:
            raise ValueError('Repository Issues is disabled. Enable it in Settings or use --enable-issues with Administration write.')
    visible = api(BASE+'/issues?state=all&per_page=100', pages=True)
    previous = {}
    for issue in visible:
        marker = MARKER.search(issue['body'] or '') if 'pull_request' not in issue else None
        if marker:
            key = marker[1]
            if key in previous:
                raise ValueError(f'Duplicate stable issue identifier {key}')
            previous[key] = issue
    stale = set(previous)-objects.keys()
    if stale:
        raise ValueError(f'Unplanned tracked issues require review: {sorted(stale)}')
    milestones = indexed(api(BASE+'/milestones?state=all&per_page=100',pages=True),'title')
    labels = indexed(api(BASE+'/labels?per_page=100',pages=True),'name')
    missing_milestones = []
    mile = {}
    milestone_failures = []
    for mid,(name,scope) in roadmap.items():
        title = f'{mid} — {name}'
        if title not in milestones:
            missing_milestones.append(mid)
            if not apply:
                continue
            assert mid=='F1' or mid.startswith('M')
            prerequisite = ('V1 sequencing is independent of this deferred backlog. Qualify prerequisites per capability.'
                if mid=='F1' else 'Pin the fork and establish the stock baseline.' if mid=='M0'
                else f'Entry requires review of the documented M{int(mid[1])-1} exit evidence. Earlier research remains within the roadmap’s permitted scope.')
            refs = ', '.join(requirements[ref]['test'] for ref in objects[mid]['refs'])
            description = (f'{scope}\n\nPrerequisites and entry: {prerequisite}\n\n'
                           f'Applicable verification: {refs}. Review the exit gate and evidence explicitly.\n\n'
                           f'{doc_link("ROADMAP.md")}\n{doc_link("TEST_PLAN.md")}')
            try:
                milestones[title] = api(BASE+'/milestones','POST',dict(title=title,description=description))
            except subprocess.CalledProcessError:
                if repo['has_issues']:
                    raise
                milestone_failures.append(mid)
                continue
        mile[mid] = milestones[title]
    taxonomy = {f'{k}:{v}':k for k,values in LABELS.items() for v in values.split()}
    taxonomy.update({x:'cross-cutting' for x in EXTRA_LABELS})
    if apply:
        for name, family in taxonomy.items():
            if name not in labels:
                labels[name] = api(BASE+'/labels','POST',dict(name=name,
                    color={'type':'1D76DB','area':'5319E7','scope':'0E8A16','cross-cutting':'B60205'}[family],
                    description=f'MountWeazle {family} classification: {name.split(":")[-1]}'))
    if matching:
        project = matching[0]
    elif apply and not repo_only:
        project = mutation('createProjectV2','CreateProjectV2Input',
            dict(ownerId=context['viewer']['id'],repositoryId=context['repository']['id'],title=TITLE),
            'projectV2 { id number title url public }')['projectV2']
    else:
        project = None
    print(f'Milestones missing: {missing_milestones}; tracked issues already present: {len(previous)}; project: {project}',flush=True)
    record = {'baseline': '1.0','repository': URL,'published_document_commit': REVISION,
        'baseline_sha256': {n:hashlib.sha256((doc/n).read_bytes()).hexdigest()
                            for n in ('REQUIREMENTS.md','DECISIONS.md','ROADMAP.md','TRACEABILITY.csv')},
        'project': project, 'milestones': {key:{k:m[k] for k in ('id','number','title','html_url','state','due_on')}
                                          for key,m in mile.items()},
        'requirements': {key:dict(value, work=[], verification=[])
                         for key,value in requirements.items()},
        'adrs':{},'issues':{},'labels':sorted(set(taxonomy)&labels.keys())}
    initial = set(previous)
    for key in sorted(objects, key=lambda k: objects[k]['kind'] != 'parent'):
        item = objects[key]
        if key not in previous:
            if not apply or not repo['has_issues'] or item['milestone'] not in mile:
                continue
            previous[key] = api(BASE+'/issues','POST',dict(title=item['title'],
                body=issue_body(key,item,requirements,roadmap),milestone=mile[item['milestone']]['number'],
                labels=item['labels']))
            print(f'Created #{previous[key]["number"]} {key}',flush=True)
        issue = previous[key]
        if issue['milestone'] is None or issue['milestone']['number'] != mile[item['milestone']]['number']:
            raise ValueError(f'Unexpected milestone for #{issue["number"]}')
        rec = {k:issue[k] for k in ('number','html_url','node_id','state')}
        rec.update(item)
        record['issues'][key] = rec
        for ref in item['refs']:
            if item['kind'] != 'parent':
                record['requirements'][ref]['verification' if item['kind']=='verification' else 'work'].append({'number':rec['number'],'url':rec['html_url']})
        for adr in item['adrs']:
            record['adrs'].setdefault(adr,[]).append({'number':rec['number'],'url':rec['html_url']})
    record['work_plan'] = objects
    record['issues_enabled'] = repo['has_issues']
    record['milestone_write_failures'] = milestone_failures
    record['initial_issue_count'] = len(initial)
    if apply:
        persisted(mapping_path,record)
    if not project or repo_only:
        gaps = [key for key in objects if key not in previous]
        print(f'Repository inventory: {len(previous)} actual tracked issues; {len(gaps)} missing; '
              f'{len(mile)}/{len(roadmap)} milestones; {len(record["labels"])} planned labels present. '
              'Project configuration unverified in this run.')
        if not apply and (gaps or missing_milestones or not project):
            raise ValueError('Remote setup is incomplete')
        return
    pid = project['id']
    data = project_data(pid)
    if apply and not any(x['id']==context['repository']['id'] for x in data['repositories']['nodes']):
        mutation('linkProjectV2ToRepository','LinkProjectV2ToRepositoryInput',
                {'projectId':pid,'repositoryId':context['repository']['id']},'repository { id }')
    fields = indexed(data['fields']['nodes'],'name')
    def options(names):
        return [{'name':n,'color':'GRAY','description':''} for n in names]
    if apply:
        for name in SELECT.keys() | set(TEXT_FIELDS):
            if name in fields:
                if name=='Status':
                    old = {i['name']:i for i in fields[name]['options']}
                    if old.keys() == {'Todo','In Progress','Done'} and data['items']['totalCount']==0:
                        old['Backlog'] = dict(old.pop('Todo'), name='Backlog')
                        desired = [old[n] if n in old else options([n])[0] for n in SELECT[name]]
                    else:
                        desired = [*old.values(), *options([n for n in SELECT[name] if n not in old])]
                    if desired != fields[name]['options']:
                        mutation('updateProjectV2Field','UpdateProjectV2FieldInput',
                            dict(fieldId=fields[name]['id'],singleSelectOptions=desired),'projectV2Field { __typename }')
            else:
                config=dict(projectId=pid,name=name,dataType='SINGLE_SELECT' if name in SELECT else 'TEXT')
                if name in SELECT:
                    config['singleSelectOptions']=options(SELECT[name])
                mutation('createProjectV2Field','CreateProjectV2FieldInput',config,'projectV2Field { __typename }')
        data = project_data(pid)
        fields = indexed(data['fields']['nodes'],'name')
        existing = {i['content']['id']:i['id'] for i in data['items']['nodes'] if i['content'] and 'id' in i['content']}
        pull = api(BASE+'/pulls/1')
        if not pull['merged'] or pull['merge_commit_sha'] != 'e6396e9ca5fa8b58b8bfbb76805443cc215c339c':
            raise ValueError('Unexpected stock baseline provenance PR')
        wanted = [i['node_id'] for i in previous.values()] + [pull['node_id']]
        added = set(wanted)-existing.keys()
        batch('addProjectV2ItemById','AddProjectV2ItemByIdInput',
              [dict(projectId=pid,contentId=i) for i in sorted(added)],'item { id }')
        # Project items can take several seconds to appear in the read API.
        for delay in (0, 1, 2, 4, 8):
            if delay:
                time.sleep(delay)
            data = project_data(pid)
            existing = {i['content']['id']:i['id'] for i in data['items']['nodes']
                        if i['content'] and 'id' in i['content']}
            if set(wanted) <= existing.keys():
                break
        else:
            raise ValueError('Project item indexing is incomplete; rerun --apply after GitHub catches up')
        already_set = {row['id']:{entry['field']['id'] for entry in row['fieldValues']['nodes']
                                 if entry and entry.get('field')} for row in data['items']['nodes']}
        values = []
        for key,item in objects.items():
            iid = previous[key]['node_id']
            for name,value in {'Status':'Backlog','Target release':item['target'],
                    'Verification status':'In Progress' if key in ('stock','verify-M0') else 'Not Started',
                    'Requirement references':', '.join(item['refs']),
                    'ADR references':', '.join(item['adrs']),
                    'Verification method': 'See issue acceptance tests and evidence ledger',
                    **({'Hardware validation':'Required'} if 'hardware-validation' in item['labels'] else {})}.items():
                if value:
                    field=fields[name]
                    if field['id'] in already_set.get(existing[iid], set()) and not (name=='Status' and iid in added):
                        continue
                    val={'singleSelectOptionId':next(o['id'] for o in field['options'] if o['name']==value)} if name in SELECT else {'text':value}
                    values.append(dict(projectId=pid,itemId=existing[iid],fieldId=field['id'],value=val))
        batch('updateProjectV2ItemFieldValue','UpdateProjectV2ItemFieldValueInput',values,'projectV2Item { id }')
        views = indexed(data['views']['nodes'],'name')
        for name,(layout,filter_) in VIEWS.items():
            if name in views:
                continue
            visible_names = ('Title','Milestone','Target release','Status','Verification status',
                             'Requirement references','ADR references','Hardware validation')
            configuration = {'visibleFieldIds':[fields[n]['id'] for n in visible_names if n in fields]}
            view=mutation('createProjectV2View','CreateProjectV2ViewInput',
                dict(projectId=pid,name=name,layout=layout,configuration=configuration),
                'projectV2View { id }')['projectV2View']
            mutation('updateProjectV2View','UpdateProjectV2ViewInput',
                     dict(viewId=view['id'],filter=filter_),'projectV2View { id }')
        links=get_links([i['node_id'] for i in previous.values()])
        parents, dependencies=[],[]
        for key,item in objects.items():
            iid=previous[key]['node_id']
            if item['kind']!='parent':
                parent=previous[item['milestone']]['node_id']
                current=links[iid]['parent']
                if current and current['id']!=parent:
                    raise ValueError(f'Unexpected parent for {key}')
                if not current:
                    parents.append(dict(issueId=parent,subIssueId=iid))
            seen={b['id'] for b in links[iid]['blockedBy']['nodes']}
            for blocker in item['blocks']:
                bid=previous[blocker]['node_id']
                if bid not in seen:
                    dependencies.append(dict(issueId=iid,blockingIssueId=bid))
        batch('addSubIssue','AddSubIssueInput',parents,'clientMutationId')
        batch('addBlockedBy','AddBlockedByInput',dependencies,'clientMutationId')
    data=project_data(pid)
    links=get_links([i['node_id'] for i in previous.values()])
    content_ids={item['content']['id'] for item in data['items']['nodes'] if item['content'] and 'id' in item['content']}
    missing=[]
    dependency_count=0
    remote_fields={field['name'] for field in data['fields']['nodes']}
    remote_views={view['name']:view for view in data['views']['nodes']}
    missing += [f'field:{name}' for name in sorted((set(SELECT)|set(TEXT_FIELDS))-remote_fields)]
    for name,(layout,filter_) in VIEWS.items():
        view=remote_views.get(name)
        if view is None or view['layout'] != layout or (view.get('filter') or '') != filter_:
            missing.append(f'view configuration:{name}')
    if not any(entry['id']==context['repository']['id'] for entry in data['repositories']['nodes']):
        missing.append('repository project linkage')
    pull=api(BASE+'/pulls/1')
    if pull['node_id'] not in content_ids:
        missing.append('stock provenance PR project association')
    for key,item in objects.items():
        if key not in previous:
            missing.append(f'issue:{key}')
            continue
        iid=previous[key]['node_id']
        if iid not in content_ids:
            missing.append(f'project item:{key}')
        actual=links[iid]
        if item['kind']!='parent' and (actual['parent'] is None or
                actual['parent']['id']!=previous[item['milestone']]['node_id']):
            missing.append(f'parent:{key}')
        blocker_ids={b['id'] for b in actual['blockedBy']['nodes']}
        for blocker in item['blocks']:
            if blocker not in previous or previous[blocker]['node_id'] not in blocker_ids:
                missing.append(f'dependency:{key}:{blocker}')
            else:
                dependency_count+=1
    record.update(fields=[item['name'] for item in data['fields']['nodes']], views=data['views']['nodes'],
                  dependency_count=dependency_count, project_item_count=data['items']['totalCount'],
                  missing=missing)
    if apply:
        persisted(mapping_path,record)
    elif mapping_path.exists():
        saved=json.loads(mapping_path.read_text())
        for name in ('baseline_sha256','milestones','adrs','requirements'):
            if record[name] != saved[name]:
                missing.append(f'companion-map drift:{name}')
    if missing:
        raise ValueError(f'Remote coverage or relationship gaps: {missing}')
    print(f'Post-creation audit passed: {len(previous)} issues, {dependency_count} native dependencies, '
          f'{data["items"]["totalCount"]} project items, {len(data["views"]["nodes"])} views.',flush=True)
    return record

if __name__ == '__main__':
    main()
