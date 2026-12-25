import subprocess,random,sys,time,re,shutil
mode,seed=sys.argv[1],sys.argv[2]; random.seed(mode+seed); v=f"/tmp/vault-{mode}-{seed}"; shutil.rmtree(v,1)
J=["java","-cp","out:lib/*","Vault"]; t=dict(rounds=0,openfail=0,damaged=0,leftovers=0); last=0; lost=0
def rec(l):
    f,d,x=map(int,re.findall(r"\d+",l)); t["damaged"]+=d; t["leftovers"]+=x; return f-d
for r in range(15):
    p=subprocess.Popen(J+["fill",v,mode],stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True)
    l=p.stdout.readline()
    if not l.startswith("opened"): t["openfail"]+=1; print(p.communicate()[1][-300:]); continue
    n=rec(l); lost+=n<last; last=n
    p.stdout.readline(); time.sleep(random.uniform(.01,.35)); p.kill(); p.wait(); t["rounds"]+=1
o=subprocess.run(J+["check",v,mode],capture_output=True,text=True).stdout; f=rec(o)
o2=subprocess.run(J+["check",v,mode],capture_output=True,text=True).stdout
print(mode,seed,t,"good files",f,"rounds that lost files",lost,"after cleanup:",o2.strip())
