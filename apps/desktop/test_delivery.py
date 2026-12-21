from pathlib import Path
import tempfile
import unittest

ns={'__name__':'test'}
exec(Path(__file__).with_name("delivery.py").read_text(),ns)
review,run=ns['review'],ns['invoke']


class Branch(unittest.TestCase):
    def test_only_fresh_branch(self):
        with tempfile.TemporaryDirectory() as tmp:
            repo=Path(tmp)/'repo'
            run(tmp,'git','init','-q','-b','main',str(repo))
            run(repo,'git','-c','user.name=Test','-c','user.email=test@example.org','commit','--allow-empty','-qm','base')
            before=run(repo,'git','rev-parse','HEAD')
            args=(str(repo),{'lesson/README.md':'第一版'.encode()},'AI-001',1,'github')
            diff,key=review(*args)
            self.assertIn('第一版',diff)
            with self.assertRaises(ValueError):
                review(str(repo),{'lesson/README.md':b'changed'},*args[2:],key)
            result,_=review(*args,key)
            branch,commit=result.splitlines()[:2]
            self.assertEqual(run(repo,'git','rev-parse',branch),commit)
            self.assertEqual(run(repo,'git','rev-parse','HEAD'),before)
            with self.assertRaises(ValueError):
                review(*args,key)

    def test_tracking_only_retries_reads(self):
        calls=[]
        def fake(root,*args):
            calls.append(args)
            if len(calls)==1:
                raise ValueError("busy")
            return ['','','[{"headSha":"B"}]','[{"sha":"A","id":1,"environment":"pages"}]','[{"state":"pending"}]'][len(calls)]
        text=ns['tracking'](None,'demo/repo','A',fake)
        self.assertIn('没有工作流',text)
        self.assertIn('pending',text)
        self.assertEqual(calls[0],calls[1])

    def test_status(self):
        with tempfile.TemporaryDirectory() as tmp:
            for path in ('../outside','A/../B','A.B'):
                with self.assertRaises(ValueError):
                    ns['snapshot'](Path(tmp),path,'ABC','github','test')


if __name__=='__main__':
    unittest.main()
