#!/usr/bin/env python3
"""Independent parsers verify outputs produced by the real WASM runtime."""
from pathlib import Path
import hashlib, json, os, struct, subprocess, sys, xml.etree.ElementTree as ET, zipfile, zlib
if os.name != 'nt':
    from PIL import Image, ImageChops

root=Path(sys.argv[1]).resolve()
report=json.loads((root/'report.json').read_text(encoding="utf-8"))
assert report.get('status')=='PASS', report
checks={}
native_outputs = {Path(item['output']['path']).name: item['output']
                  for item in report['results'] if 'output' in item}
native_outputs.update({Path(item['path']).name: item for item in report.get('page_outputs', [])})
for path in sorted(root.glob('*.png')):
    if path.name=='pixel.png': continue
    payload=path.read_bytes()
    assert payload[:8]==b'\x89PNG\r\n\x1a\n'
    pos=8
    chunks=[]
    while pos < len(payload):
        size=struct.unpack('>I',payload[pos:pos+4])[0]
        kind=payload[pos+4:pos+8]
        data=payload[pos+8:pos+8+size]
        crc=struct.unpack('>I',payload[pos+8+size:pos+12+size])[0]
        assert zlib.crc32(kind+data)&0xffffffff==crc, (path.name,kind)
        chunks.append(kind.decode('ascii'))
        pos += size+12
    assert pos==len(payload) and chunks[-1]=='IEND'
    expected=72 if path.name.startswith('long72') else 300 if path.name=='long300.png' else 150
    if os.name == 'nt':
        decoded = native_outputs[path.name]
        assert decoded['full_decode'] and decoded['nonwhite_content'], decoded
        assert decoded['width'] > 500 and decoded['height'] > 500, decoded
        assert all(abs(d-expected) < 0.02 for d in decoded['dpi']), decoded
        checks[path.name] = {
            **decoded, 'crc_all_chunks': True,
            'parser': 'native png decoder; independent Python chunk CRC checks',
        }
    else:
        with Image.open(path) as im:
            im.load()
            assert im.mode=='RGB' and im.width > 500 and im.height > 500
            assert ImageChops.difference(im,Image.new('RGB',im.size,'white')).getbbox()
            dpi=im.info.get('dpi')
            expected=72 if path.name.startswith('long72') else 300 if path.name=='long300.png' else 150
            assert dpi and all(abs(d-expected)<0.02 for d in dpi), (path.name,dpi)
            checks[path.name]={'kind':'PNG','bytes':len(payload),'size':im.size,'dpi':dpi,'crc_all_chunks':True,'full_decode':True,'nonwhite_content':True}

ns={'w':'http://schemas.openxmlformats.org/wordprocessingml/2006/main','r':'http://schemas.openxmlformats.org/package/2006/relationships'}
with zipfile.ZipFile(root/'word.docx') as archive:
    assert archive.testzip() is None
    for name in archive.namelist():
        if name.endswith(('.xml','.rels')):
            ET.fromstring(archive.read(name))
    document=ET.fromstring(archive.read('word/document.xml'))
    text=''.join(t.text or '' for t in document.findall('.//w:t',ns))
    assert all(token in text for token in ('TOKEN-END-55','中文内容 54','粗体','斜体','删除线','已完成','待办'))
    toc=document.find('.//w:fldSimple',ns)
    assert toc is not None and 'TOC' in toc.get('{'+ns['w']+'}instr','')
    table_headers=document.findall('.//w:tblHeader',ns)
    assert table_headers
    media=[name for name in archive.namelist() if name.startswith('word/media/')]
    assert any(name.endswith('.svg') for name in media) and any(name.endswith('.png') for name in media)
    links=ET.fromstring(archive.read('word/_rels/document.xml.rels'))
    assert any(e.get('Target')=='https://treedeep.cn' for e in links)
    if '扩展表说明' in (root/'word.md').read_text(encoding="utf-8"):
        assert len(table_headers)>=3
        assert document.findall('.//w:gridSpan',ns)
        assert all(token in text for token in ('组标题','头甲','头乙','头丙','跨列内容','尾列','额外内容','扩展表说明'))
    checks['word.docx']={'kind':'DOCX','zip_crc':True,'all_xml_parse':True,'repeated_header_rows':len(table_headers),'grid_spans':len(document.findall('.//w:gridSpan',ns)),'rows':len(document.findall('.//w:tr',ns)),'svg_and_png_embedded':True,'toc_field':True,'hyperlink':True,'final_token':True,'media':media}

if os.name == 'nt':
    parsed = native_outputs['rich.pdf']
    assert parsed['page_count'] > 1 and parsed['parsed_objects'] > 10, parsed
    assert parsed['outline_navigation'] and parsed['bookmark_count'] >= 3, parsed
    assert parsed['text_operations'] > 0, parsed
    # Older lopdf versions do not fully apply these Type0 ToUnicode maps.
    # Verify searchable text independently with pypdf, without weakening the gate.
    import pypdf
    pdf_path = root/'rich.pdf'
    pdf = pypdf.PdfReader(pdf_path, strict=True)
    text = '\n'.join(page.extract_text() for page in pdf.pages)
    assert 'TOKEN-END-55' in text and '中文内容 54' in text, text
    assert all(f'中文内容 {index}' in text for index in range(55)), text
    assert all(token in text for token in ('粗体', '斜体', '删除线', '已完成', '待办')), text

    def read_outline(items, depth=1):
        titles, maximum_depth = [], depth
        for item in items:
            if isinstance(item, list):
                nested, nested_depth = read_outline(item, depth+1)
                titles.extend(nested)
                maximum_depth = max(maximum_depth, nested_depth)
            else:
                titles.append(item.get('/Title'))
        return titles, maximum_depth

    titles, depth = read_outline(pdf.outline)
    assert titles == ['实际 WASM 验收', '表格', '扩展表格', '末尾标题'], titles
    assert depth >= 2, depth
    assert len(pdf.pages) == parsed['page_count']
    pdf_hash = hashlib.sha256(pdf_path.read_bytes()).hexdigest()
    text_check = {
        'parser': 'pypdf', 'version': pypdf.__version__, 'pdf_sha256': pdf_hash,
        'pages': len(pdf.pages), 'outline_titles': titles, 'outline_depth': depth,
        'final_marker_extracted': True, 'chinese_extracted': True,
        'all_55_table_rows': True, 'rich_text_preserved': True,
    }
    checks['rich.pdf'] = {'kind': 'PDF', 'native_structure': parsed,
                          'independent_text_and_outline': text_check}
    (root/'pdf-extracted-text.txt').write_text(text, encoding='utf-8')
    (root/'pdf-independent-verification.json').write_text(
        json.dumps(text_check, ensure_ascii=False, indent=2)+'\n', encoding='utf-8')
else:
    qpdf=subprocess.run(['qpdf','--check',str(root/'rich.pdf')],capture_output=True,text=True)
    assert qpdf.returncode==0, qpdf.stdout+qpdf.stderr
    pdf=subprocess.run([str(Path(__file__).with_name('inspect-pdf')),str(root/'rich.pdf')],capture_output=True,text=True)
    assert pdf.returncode==0,pdf.stdout+pdf.stderr
    checks['rich.pdf']={'kind':'PDF','qpdf_check':True,**json.loads(pdf.stdout)}
assert (root/'long72.png').read_bytes() == (root/'long72-off.png').read_bytes(), 'PDF setting changed PNG output'
assert (root/'html.html').read_bytes() == (root/'html-off.html').read_bytes(), 'PDF setting changed HTML output'
with zipfile.ZipFile(root/'word.docx') as enabled, zipfile.ZipFile(root/'word-off.docx') as disabled:
    assert set(enabled.namelist()) == set(disabled.namelist())
    assert all(enabled.read(name) == disabled.read(name) for name in enabled.namelist()), 'PDF setting changed Word content'
checks['pdf_setting_does_not_change_other_formats'] = {'png_bytes': True, 'html_bytes': True, 'docx_contents': True}
if os.name == 'nt':
    subprocess.run([sys.executable, str(Path(__file__).with_name('verify-pdf-page-numbers.py')), str(root)], check=True)
    checks['pdf_page_numbers'] = json.loads((root/'pdf-page-number-verification.json').read_text(encoding='utf-8'))
component = root/'input-plugin.wasm'
if not component.exists(): component = Path(report['component'])
checks['component_sha256']=hashlib.sha256(component.read_bytes()).hexdigest()
if (root/'component-input.json').exists():
    assert checks['component_sha256']==json.loads((root/'component-input.json').read_text(encoding="utf-8"))['sha256']
result={'status':'PASS','not_ui_acceptance':True,
        'verifier_sha256':hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
        'artifact_sha256':{p.name:hashlib.sha256(p.read_bytes()).hexdigest()
                           for p in root.iterdir() if p.suffix in ('.pdf','.docx','.png','.html') and p.name != 'pixel.png'},
        'independent_artifact_checks':checks}
(root/'artifact-verification.json').write_text(json.dumps(result,ensure_ascii=False,indent=2)+'\n',encoding='utf-8')
print(json.dumps(result,ensure_ascii=False,indent=2))
