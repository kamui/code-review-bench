package githosts
import ("fmt";"testing";"net/http";"strings";"io";"os";"log";"github.com/hashicorp/go-retryablehttp")
type offlineOrgs struct{ calls int }
func(m *offlineOrgs)RoundTrip(r *http.Request)(*http.Response,error){
 m.calls++
 body,err:=io.ReadAll(r.Body);if err!=nil{return nil,err}
 name:="alpha"
 if strings.Contains(string(body),"beta"){name="beta"}else if !strings.Contains(string(body),"alpha"){return nil,fmt.Errorf("unexpected query")}
 data:=fmt.Sprintf(`{"data":{"organization":{"repositories":{"edges":[{"node":{"name":"project","nameWithOwner":"%s/project"}}],"pageInfo":{"hasNextPage":false}}}}}`,name)
 return &http.Response{StatusCode:200,Status:"200 OK",Header:make(http.Header),Body:io.NopCloser(strings.NewReader(data)),Request:r},nil
}
func TestProviderImpact(t *testing.T){
 logger=log.New(io.Discard,"",0)
 for _,v:=range []struct{mode string;orgs []string;keep int}{{"file",nil,2},{"plain",[]string{"alpha","beta"},7}}{
 client:=retryablehttp.NewClient();mock:=new(offlineOrgs);client.HTTPClient.Transport=mock;client.Logger=nil
 gh:=GitHubHost{Orgs:v.orgs,SkipUserRepos:true,HttpClient:client,APIURL:"https://example.invalid/graphql"}
 repos,err:=gh.describeRepos();if err!=nil{t.Fatal(err)}
 if mock.calls!=len(v.orgs)||len(repos.Repos)!=len(v.orgs){t.Fatal("organization control failed")}
 fmt.Printf("%s org calls=%d repositories discovered=%d\n",v.mode,mock.calls,len(repos.Repos))
 dir:=t.TempDir()
 for i:=1;i<=7;i++{if e:=os.WriteFile(fmt.Sprintf("%s/test.2020010%d010101.bundle",dir,i),[]byte("dummy"),0600);e!=nil{t.Fatal(e)}}
 if e:=pruneBackups(dir,v.keep);e!=nil{t.Fatal(e)}
 remaining,e:=os.ReadDir(dir);if e!=nil||len(remaining)!=v.keep{t.Fatal("retention control failed")}
 fmt.Printf("%s configured keep=%d remaining dummy bundles=%d of 7\n",v.mode,v.keep,len(remaining))
 }
}
