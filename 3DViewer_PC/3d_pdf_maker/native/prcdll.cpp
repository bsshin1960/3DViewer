// STEP → 3D PDF 변환기용 C 인터페이스. Asymptote PRC 라이브러리(LGPL-3.0) 위에 얹은 얇은 층.
#include <sstream>
#include <iostream>
#include <list>
#include <set>
#include <stack>
#define private public
#define protected public
#include "prc/oPRCFile.h"
#undef private
#undef protected
#include <fstream>
#include <string>
#include <map>
#include <vector>
#include <algorithm>
#include <cmath>
#define API extern "C" __declspec(dllexport)
using namespace prc; using std::string;
struct Doc { std::ofstream out; oPRCFile *f; Doc(const wchar_t*p,double u):out(p,std::ios::binary|std::ios::trunc),f(new oPRCFile(out,u)){} ~Doc(){delete f;} };
static string S(const char*s){return s?string(s):string();}
API void* prc_new(const wchar_t* path,double unit){ try{ Doc*d=new Doc(path,unit); if(!d->out){delete d;return 0;} return d;}catch(...){return 0;} }
API void prc_free(void*h){ delete (Doc*)h; }
API int prc_style(void*h,double r,double g,double b,double a,double e){
  PRCmaterial m; m.ambient=RGBAColour(r*.2,g*.2,b*.2,a); m.diffuse=RGBAColour(r,g,b,a); m.emissive=RGBAColour(r*e,g*e,b*e,a);
  m.specular=RGBAColour(.12,.12,.12,a); m.alpha=a; m.shininess=.25; return (int)((Doc*)h)->f->addMaterial(m); }
API int prc_line_style(void*h,double r,double g,double b,double w){ return (int)((Doc*)h)->f->addColourWidth(RGBAColour(r,g,b),w); }
API int prc_part(void*h,const char*name,const double*bb){
  PRCPartDefinition*p=new PRCPartDefinition(S(name)); p->min=PRCVector3d(bb[0],bb[1],bb[2]); p->max=PRCVector3d(bb[3],bb[4],bb[5]);
  return (int)((Doc*)h)->f->addPartDefinition(p); }
// 면(face)마다 삼각형 수와 색을 받아 PRC 메시 하나를 부품에 넣는다.
API int prc_mesh(void*h,int part,const char*name,unsigned nP,const double*P,unsigned nT,const unsigned*T,unsigned nN,const double*N,const unsigned*NI,unsigned nF,const unsigned*cnt,const int*style,double crease,int closed){
  oPRCFile*f=((Doc*)h)->f; PRC3DTess*t=new PRC3DTess; t->crease_angle=crease; t->has_faces=nF>1;
  t->coordinates.assign(P,P+3*(size_t)nP); const unsigned st=nN?2:1; t->triangulated_index.resize(3*st*(size_t)nT);
  if(nN){ t->normal_coordinate.assign(N,N+3*(size_t)nN); for(size_t i=0;i<3*(size_t)nT;i++){ t->triangulated_index[2*i]=NI[i]*3; t->triangulated_index[2*i+1]=T[i]*3; } }
  else for(size_t i=0;i<3*(size_t)nT;i++) t->triangulated_index[i]=T[i]*3;
  bool same=true; for(unsigned i=1;i<nF;i++) if(style[i]!=style[0]) same=false;
  unsigned start=0;
  for(unsigned i=0;i<nF;i++){ PRCTessFace*q=new PRCTessFace; q->used_entities_flag=PRC_FACETESSDATA_Triangle; q->start_triangulated=start;
    q->sizes_triangulated.push_back(cnt[i]); start+=cnt[i]*3*st; if(!same) q->line_attributes.push_back((uint32_t)style[i]); t->addTessFace(q); }
  PRCPolyBrepModel*b=new PRCPolyBrepModel(S(name)); b->index_tessellation=f->add3DTess(t); b->is_closed=closed!=0; b->index_of_line_style=(uint32_t)style[0];
  return (int)f->fileStructures[0]->part_definitions[part]->addPolyBrepModel(b); }
// idx: [점 개수, 점 번호...] 반복
API int prc_wire(void*h,int part,const char*name,unsigned nP,const double*P,unsigned nI,const unsigned*I,int style){
  oPRCFile*f=((Doc*)h)->f; PRC3DWireTess*t=new PRC3DWireTess; t->coordinates.assign(P,P+3*(size_t)nP);
  for(unsigned i=0;i<nI;){ unsigned n=I[i++]; t->wire_indexes.push_back(n); while(n--) t->wire_indexes.push_back(I[i++]*3); }
  PRCPolyWire*w=new PRCPolyWire(S(name)); w->index_tessellation=f->add3DWireTess(t); w->index_of_line_style=(uint32_t)style;
  return (int)f->fileStructures[0]->part_definitions[part]->addPolyWire(w); }
API int prc_occ(void*h,const char*name,int part,unsigned nSon,const int*son,const double*m,unsigned nA,const char**key,const char**val){
  PRCProductOccurrence*o=new PRCProductOccurrence(S(name)); if(part>=0) o->index_part=(uint32_t)part;
  for(unsigned i=0;i<nSon;i++) o->index_son_occurrence.push_back((uint32_t)son[i]);
  if(m) o->location=new PRCGeneralTransformation3d(m);
  for(unsigned i=nA;i-->0;){ PRCAttribute a(S(key[i])); a.addKey(PRCSingleAttribute(S(key[i]),S(val[i]))); o->addAttribute(a); }
  return (int)((Doc*)h)->f->addProductOccurrence(o); }
API long long prc_finish(void*h,int root){ Doc*d=(Doc*)h; d->f->groups.top().product_occurrence->index_son_occurrence.push_back((uint32_t)root);
  if(!d->f->finish()) return -1; d->out.flush(); long long n=(long long)d->out.tellp(); return d->out?n:-1; }
// 깊이 버퍼 그리기: T = 삼각형마다 화면 좌표 9개(x,y,z), S = 밝기 적용한 색 3개, N = 법선 3개
API int prc_raster(int W,int H,unsigned n,const float*T,const unsigned char*S,const float*N,const unsigned char*bg,int outline,unsigned char*out){
  std::vector<float> Z((size_t)W*H,1e30f); std::vector<int> I((size_t)W*H,-1);
  for(unsigned t=0;t<n;t++){ const float*p=T+9*(size_t)t; float x0=p[0],y0=p[1],x1=p[3],y1=p[4],x2=p[6],y2=p[7]; float A=(x1-x0)*(y2-y0)-(x2-x0)*(y1-y0); if(!(fabsf(A)>1e-9f)) continue;
    int xa=std::max(0,(int)ceilf(std::min(x0,std::min(x1,x2))-.5f)),xb=std::min(W-1,(int)floorf(std::max(x0,std::max(x1,x2))-.5f)),ya=std::max(0,(int)ceilf(std::min(y0,std::min(y1,y2))-.5f)),yb=std::min(H-1,(int)floorf(std::max(y0,std::max(y1,y2))-.5f));
    float dz1=(p[5]-p[2]),dz2=(p[8]-p[2]);
    for(int y=ya;y<=yb;y++){ float py=y+.5f-y0; for(int x=xa;x<=xb;x++){ float px=x+.5f-x0; float u=(px*(y2-y0)-py*(x2-x0))/A,v=(py*(x1-x0)-px*(y1-y0))/A; if(u<-1e-5f||v<-1e-5f||u+v>1.00001f) continue;
      float z=p[2]+u*dz1+v*dz2; size_t k=(size_t)y*W+x; if(z<Z[k]){Z[k]=z;I[k]=(int)t;} } } }
  for(size_t k=0;k<(size_t)W*H;k++) for(int c=0;c<3;c++) out[3*k+c]=I[k]<0?bg[c]:S[3*(size_t)I[k]+c];
  if(outline) for(int y=0;y+1<H;y++) for(int x=0;x+1<W;x++){ size_t k=(size_t)y*W+x; int a=I[k]; for(int d=0;d<2;d++){ size_t q=d?k+W:k+1; int b=I[q]; if(a==b) continue; bool e=a<0||b<0;
      if(!e){ const float*p=N+3*(size_t)a,*r=N+3*(size_t)b; e=fabsf(p[0]*r[0]+p[1]*r[1]+p[2]*r[2])<.88f; if(!e){ float s=std::max(fabsf(p[2]),.15f); e=fabsf(Z[k]-Z[q])>4.f/s; } }
      if(e){ size_t w=a<0?q:k; for(int c=0;c<3;c++) out[3*w+c]=(unsigned char)(S[3*(size_t)I[w]+c]*.28f); } } }
  return 0; }
API int prc_unique(void*h,int occ,char*buf,int cap){ oPRCFile*f=((Doc*)h)->f; PRCProductOccurrence*o=f->fileStructures[0]->product_occurrences[occ]; string s=f->calculate_unique_name(o,NULL);
  // Acrobat은 숨김을 아래 도형에 물려주지 않으므로 도형의 이름도 함께 돌려준다(구분 문자 1)
  if(o->index_part!=(uint32_t)-1){ PRCPartDefinition*p=f->fileStructures[0]->part_definitions[o->index_part]; for(PRCRepresentationItemList::const_iterator i=p->representation_item.begin();i!=p->representation_item.end();++i) s+='\x01'+f->calculate_unique_name(*i,o); }
  int n=(int)std::min(s.size(),(size_t)cap); memcpy(buf,s.data(),n); return n; }
